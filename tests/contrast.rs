//! WCAG contrast of the sheet's colour tokens, computed from castle.css
//! itself: every text token on every surface it sits on, and the hue tokens
//! over the whole hue range, in both themes. AA is 4.5:1 for words and 3:1
//! for a line or dot that carries meaning and for large text.

use castle_design::CSS;

const AA_TEXT: f64 = 4.5;
const AA_LARGE_OR_LINE: f64 = 3.0;

#[derive(Clone, Copy, PartialEq)]
enum Theme {
    Light,
    Dark,
}

/// A colour with straight (not premultiplied) alpha, channels 0..=1.
#[derive(Clone, Copy, Debug)]
struct Rgba(f64, f64, f64, f64);

impl Rgba {
    /// This colour laid over an opaque one.
    fn over(self, below: Rgba) -> Rgba {
        let a = self.3;
        Rgba(
            self.0 * a + below.0 * (1.0 - a),
            self.1 * a + below.1 * (1.0 - a),
            self.2 * a + below.2 * (1.0 - a),
            1.0,
        )
    }

    fn luminance(self) -> f64 {
        let lin = |c: f64| {
            if c <= 0.04045 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * lin(self.0) + 0.7152 * lin(self.1) + 0.0722 * lin(self.2)
    }
}

fn contrast(a: Rgba, b: Rgba) -> f64 {
    let (la, lb) = (a.luminance(), b.luminance());
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

/// The first declaration of a custom property in the sheet.
fn token(name: &str) -> String {
    token_opt(name).unwrap_or_else(|| panic!("{name} is not declared"))
}

/// The first declaration of a custom property in the sheet, if it has one.
fn token_opt(name: &str) -> Option<String> {
    let needle = format!("{name}:");
    let mut rest = CSS;
    loop {
        let i = rest.find(&needle)?;
        let before = rest[..i].chars().last();
        // a whole name: not the tail of a longer one such as --x-name
        if matches!(before, Some(c) if c.is_whitespace() || c == '{' || c == ';') {
            let value = &rest[i + needle.len()..];
            let end = value.find(';').expect("unterminated declaration");
            return Some(value[..end].trim().to_owned());
        }
        rest = &rest[i + needle.len()..];
    }
}

/// `inner` split at its top-level commas.
fn args(inner: &str) -> Vec<&str> {
    let (mut out, mut depth, mut start) = (Vec::new(), 0, 0);
    for (i, c) in inner.char_indices() {
        match c {
            '(' => depth += 1,
            ')' => depth -= 1,
            ',' if depth == 0 => {
                out.push(inner[start..i].trim());
                start = i + 1;
            }
            _ => {}
        }
    }
    out.push(inner[start..].trim());
    out
}

/// The text between `name(` and its matching `)`, when `value` is that call.
fn call<'a>(value: &'a str, name: &str) -> Option<&'a str> {
    let inner = value.strip_prefix(name)?.strip_prefix('(')?;
    inner.strip_suffix(')')
}

fn hsl(h: f64, s: f64, l: f64) -> Rgba {
    let (s, l) = (s / 100.0, l / 100.0);
    let k = |n: f64| (n + h / 30.0).rem_euclid(12.0);
    let a = s * l.min(1.0 - l);
    let f = |n: f64| l - a * (k(n) - 3.0).min(9.0 - k(n)).clamp(-1.0, 1.0);
    Rgba(f(0.0), f(8.0), f(4.0), 1.0)
}

/// Evaluates the colour expressions castle.css uses: hex, rgb(), hsl() of
/// --hue, light-dark(), color-mix(in srgb, …), var(), transparent and none.
fn eval(value: &str, theme: Theme, hue: f64) -> Rgba {
    let value = value.trim();
    if let Some(name) = call(value, "var") {
        // an app-provided token the sheet leaves undeclared (--avatar-bg,
        // --brand) reads its fallback, as it does in an app that sets neither
        let a = args(name);
        if a.len() == 2 && token_opt(a[0]).is_none() {
            return eval(a[1], theme, hue);
        }
        return eval(&token(a[0]), theme, hue);
    }
    if let Some(inner) = call(value, "light-dark") {
        let a = args(inner);
        return eval(if theme == Theme::Light { a[0] } else { a[1] }, theme, hue);
    }
    if let Some(inner) = call(value, "color-mix") {
        let a = args(inner);
        assert_eq!(a[0], "in srgb", "only srgb mixes: {value}");
        let (first, p) = a[1].rsplit_once(' ').expect("a mix percentage");
        // a percentage, or a --tint-* token holding one
        let p = match call(p, "var") {
            Some(name) => token(name),
            None => p.to_owned(),
        };
        let p: f64 = p.trim_end_matches('%').parse::<f64>().unwrap() / 100.0;
        let (x, y) = (eval(first, theme, hue), eval(a[2], theme, hue));
        // CSS mixes premultiplied colours, then un-premultiplies
        let alpha = x.3 * p + y.3 * (1.0 - p);
        let ch = |cx: f64, cy: f64| {
            if alpha == 0.0 {
                0.0
            } else {
                (cx * x.3 * p + cy * y.3 * (1.0 - p)) / alpha
            }
        };
        return Rgba(ch(x.0, y.0), ch(x.1, y.1), ch(x.2, y.2), alpha);
    }
    if let Some(inner) = call(value, "hsl") {
        let parts: Vec<&str> = inner.split(')').collect();
        assert!(
            inner.starts_with("var(--hue"),
            "hsl() of --hue only: {value}"
        );
        let sl: Vec<f64> = parts[1]
            .split_whitespace()
            .map(|p| p.trim_end_matches('%').parse().unwrap())
            .collect();
        return hsl(hue, sl[0], sl[1]);
    }
    if let Some(inner) = call(value, "rgb") {
        let (rgb, a) = inner.split_once('/').unwrap_or((inner, "1"));
        let c: Vec<f64> = rgb
            .split_whitespace()
            .map(|n| n.parse::<f64>().unwrap() / 255.0)
            .collect();
        return Rgba(c[0], c[1], c[2], a.trim().parse().unwrap());
    }
    // none: a background that paints nothing
    if value == "transparent" || value == "none" {
        return Rgba(0.0, 0.0, 0.0, 0.0);
    }
    let hex = value
        .strip_prefix('#')
        .unwrap_or_else(|| panic!("not a colour: {value}"));
    assert_eq!(hex.len(), 6, "six-digit hex only: {value}");
    let ch = |i: usize| f64::from(u8::from_str_radix(&hex[i..i + 2], 16).unwrap()) / 255.0;
    Rgba(ch(0), ch(2), ch(4), 1.0)
}

/// The grounds words sit on: the page, an opaque surface, the second
/// surface and strong glass over the page (the castle under the glass is
/// washed toward --bg, so --bg stands in for it).
fn grounds(theme: Theme) -> Vec<(&'static str, Rgba)> {
    let bg = eval("var(--bg)", theme, 0.0);
    vec![
        ("--bg", bg),
        ("--surface", eval("var(--surface)", theme, 0.0)),
        ("--surface-2", eval("var(--surface-2)", theme, 0.0)),
        (
            "--glass-strong",
            eval("var(--glass-strong)", theme, 0.0).over(bg),
        ),
    ]
}

/// Every ground a badge or a dot can be drawn on. Where it can stand: the
/// page, a card or a table on any surface or glass, a tile, a code block or
/// an address, a sheet over its scrim and a confirm over a sheet's scrim and
/// its own. Each of those plain, under the pointer (`--hover`), and selected
/// (`--accent-soft`: a table's row, a schedule's next line, the current
/// sidebar item, a chosen option).
fn status_grounds(theme: Theme) -> Vec<(String, Rgba)> {
    let at = |v: &str| eval(v, theme, 0.0);
    let (bg, scrim) = (at("var(--bg)"), at("var(--scrim)"));
    let sheet = at(&rule_value(".sheet", "background"));
    let mut places = grounds(theme);
    places.extend([
        ("a tile", at(&rule_value(".tile", "background")).over(bg)),
        ("--bg-sunken", at("var(--bg-sunken)")),
        ("a sheet over its scrim", sheet.over(scrim.over(bg))),
        (
            "a confirm over two scrims",
            at(&rule_value(".card", "background")).over(scrim.over(scrim.over(bg))),
        ),
    ]);
    let hover = at(&rule_value("table.data tbody tr:hover > td", "background"));
    let selected = at(&rule_value("table.data tr.hl > td", "background"));
    let mut out = Vec::new();
    for (place, ground) in places {
        out.push((place.to_owned(), ground));
        out.push((format!("a hovered row on {place}"), hover.over(ground)));
        out.push((format!("a selected row on {place}"), selected.over(ground)));
    }
    out
}

struct Check(Vec<String>);

impl Check {
    fn pair(&mut self, what: &str, theme: Theme, fg: Rgba, bg: Rgba, floor: f64) {
        let ratio = contrast(fg.over(bg), bg);
        if ratio < floor {
            let theme = if theme == Theme::Light {
                "light"
            } else {
                "dark"
            };
            self.0
                .push(format!("{what} ({theme}): {ratio:.2} < {floor}"));
        }
    }

    fn done(self) {
        assert!(self.0.is_empty(), "below WCAG AA:\n{}", self.0.join("\n"));
    }
}

const THEMES: [Theme; 2] = [Theme::Light, Theme::Dark];

#[test]
fn text_tokens_meet_aa_on_every_surface() {
    let mut check = Check(Vec::new());
    for theme in THEMES {
        for text in [
            "--text",
            "--text-soft",
            "--muted",
            "--accent-text",
            "--ok-text",
            "--warn-text",
            "--err-text",
            "--info-text",
            "--ask-text",
        ] {
            let fg = eval(&format!("var({text})"), theme, 0.0);
            for (ground, bg) in grounds(theme) {
                check.pair(&format!("{text} on {ground}"), theme, fg, bg, AA_TEXT);
            }
        }
        let accent_soft = eval("var(--accent-soft)", theme, 0.0);
        for (ground, bg) in grounds(theme) {
            let fg = eval("var(--accent-text)", theme, 0.0);
            check.pair(
                &format!("--accent-text on --accent-soft over {ground}"),
                theme,
                fg,
                accent_soft.over(bg),
                AA_TEXT,
            );
        }
    }
    check.done();
}

#[test]
fn every_badge_meets_aa_on_every_ground() {
    // a badge's words on its own background, both read from its rules
    let mut check = Check(Vec::new());
    let mut badges: Vec<(String, String, String)> = [
        ".badge",
        ".badge.ok",
        ".badge.warn",
        ".badge.err",
        ".badge.info",
        ".badge.ask",
        ".badge.accent",
    ]
    .into_iter()
    .map(|rule| {
        (
            rule.to_owned(),
            rule_value(rule, "color"),
            rule_value(rule, "background"),
        )
    })
    .collect();
    // an outline badge keeps its tone's words and takes its own background
    let outline = rule_value(".badge.outline", "background");
    for i in 0..badges.len() {
        let (rule, words, _) = badges[i].clone();
        badges.push((format!("{rule}.outline"), words, outline.clone()));
    }
    // a state card's badge takes the card's tone
    let card =
        ".state-card:is(.ok, .done, .working, .waiting, .needs-decision, .blocked, .failed) .badge";
    for tones in [
        ".state-card.ok, .state-card.done",
        ".state-card.working, .state-card.waiting",
        ".state-card.needs-decision",
        ".state-card.blocked, .state-card.failed",
    ] {
        let wash = rule_value(card, "background");
        badges.push((
            format!("the badge of {tones}"),
            rule_value(tones, "--tone-text"),
            wash.replace("var(--tone)", &rule_value(tones, "--tone")),
        ));
    }
    for theme in THEMES {
        for (ground, bg) in status_grounds(theme) {
            for (badge, words, wash) in &badges {
                check.pair(
                    &format!("{badge}'s words on {ground}"),
                    theme,
                    eval(words, theme, 0.0),
                    eval(wash, theme, 0.0).over(bg),
                    AA_TEXT,
                );
            }
        }
    }
    check.done();
}

#[test]
fn a_badges_pill_shows_on_every_ground() {
    // an opaque wash can be the very colour of its ground (an accent badge in
    // a selected row), so a hairline inside the edge keeps the shape: one of
    // the two stands apart from the ground. Not a WCAG floor (the words carry
    // the meaning), only enough to see
    let shadow = rule_value_opt(".badge", "box-shadow").unwrap_or_default();
    let line = shadow
        .strip_prefix("inset 0 0 0 1px ")
        .unwrap_or("transparent");
    let mut lost = Vec::new();
    for theme in THEMES {
        for (ground, bg) in status_grounds(theme) {
            for rule in [
                ".badge",
                ".badge.ok",
                ".badge.warn",
                ".badge.err",
                ".badge.info",
                ".badge.ask",
                ".badge.accent",
            ] {
                let wash = eval(&rule_value(rule, "background"), theme, 0.0).over(bg);
                let rim = eval(line, theme, 0.0).over(wash);
                let apart = contrast(wash, bg).max(contrast(rim, bg));
                if apart < 1.08 {
                    lost.push(format!("{rule} on {ground}: {apart:.3}"));
                }
            }
        }
    }
    assert!(lost.is_empty(), "a lost pill:\n{}", lost.join("\n"));
}

#[test]
fn the_ask_bar_meets_aa_on_every_surface() {
    // a choice form's and a needs-decision state card's 4 px bar: a line that carries meaning
    let mut check = Check(Vec::new());
    for theme in THEMES {
        let fg = eval("var(--ask)", theme, 0.0);
        for (ground, bg) in grounds(theme) {
            check.pair(
                &format!("--ask on {ground}"),
                theme,
                fg,
                bg,
                AA_LARGE_OR_LINE,
            );
        }
    }
    check.done();
}

/// A declaration's value in the first rule whose selector is exactly `selector`.
fn rule_value(selector: &str, property: &str) -> String {
    let head = format!("\n{selector} {{");
    let start = CSS
        .find(&head)
        .unwrap_or_else(|| panic!("no rule {selector}"))
        + head.len();
    let body = &CSS[start..start + CSS[start..].find('}').expect("an unclosed rule")];
    body.split(';')
        .filter_map(|d| d.split_once(':'))
        .find(|(name, _)| name.trim() == property)
        .map(|(_, value)| value.trim().to_owned())
        .unwrap_or_else(|| panic!("{selector} sets no {property}"))
}

#[test]
fn a_failed_step_meets_aa_on_every_surface() {
    // the checklist's failed disc: its ! in err words on an err wash, its rim
    // in --err; read from the rule itself, so a change to it is checked too
    let mut check = Check(Vec::new());
    let rule = ".checklist .n.failed";
    let (ink, wash, rim) = (
        rule_value(rule, "color"),
        rule_value(rule, "background"),
        rule_value(rule, "border-color"),
    );
    for theme in THEMES {
        for (ground, bg) in grounds(theme) {
            let fill = eval(&wash, theme, 0.0).over(bg);
            let what = format!("a failed step's mark on {ground}");
            check.pair(&what, theme, eval(&ink, theme, 0.0), fill, AA_TEXT);
            let what = format!("a failed step's rim on {ground}");
            check.pair(&what, theme, eval(&rim, theme, 0.0), bg, AA_LARGE_OR_LINE);
        }
    }
    check.done();
}

#[test]
fn a_steppers_here_disc_meets_its_floor_on_a_card() {
    // the stepper's current-step disc carries the state, so its fill is a
    // shape (3:1). A stepper sits on a card, like the checklist, so the
    // card grounds are the claim; the tone comes from each state's own
    // rule, and the .err disc is a ring in the same tone. The halo around
    // the disc is what it touches, so it is checked against that too
    let mut check = Check(Vec::new());
    for theme in THEMES {
        let surface = eval("var(--surface)", theme, 0.0);
        let glass = eval("var(--glass-strong)", theme, 0.0).over(eval("var(--bg)", theme, 0.0));
        for rule in [
            "ol.stepper li.here",
            "ol.stepper li.here.ok",
            "ol.stepper li.here.ask",
            "ol.stepper li.here.warn",
            "ol.stepper li.here.err",
        ] {
            let step_tone = rule_value(rule, "--step-tone");
            let tone = eval(&step_tone, theme, 0.0);
            let halo = ring_colour("ol.stepper li.here i::after");
            let halo = eval(&halo.replace("var(--step-tone)", &step_tone), theme, 0.0);
            for (ground, bg) in [("--surface", surface), ("strong glass", glass)] {
                check.pair(
                    &format!("a stepper's {rule} disc in its halo on {ground}"),
                    theme,
                    tone,
                    halo.over(bg),
                    AA_LARGE_OR_LINE,
                );
            }
            check.pair(
                &format!("a stepper's {rule} disc on --surface"),
                theme,
                tone,
                surface,
                AA_LARGE_OR_LINE,
            );
            check.pair(
                &format!("a stepper's {rule} disc on strong glass"),
                theme,
                tone,
                glass,
                AA_LARGE_OR_LINE,
            );
        }
    }
    check.done();
}

#[test]
fn code_words_meet_aa_on_the_sunken_ground() {
    // a diff's lines and a log's marks sit on --bg-sunken, which is no
    // surface the text-token test covers; read each colour from its rule
    let mut check = Check(Vec::new());
    for theme in THEMES {
        let bg = eval("var(--bg-sunken)", theme, 0.0);
        for rule in [
            "pre.diff .add",
            "pre.diff .del",
            "pre.diff .hunk",
            "pre.diff .meta",
        ] {
            let fg = eval(&rule_value(rule, "color"), theme, 0.0);
            check.pair(&format!("{rule} on --bg-sunken"), theme, fg, bg, AA_TEXT);
        }
        for text in ["--text", "--muted", "--accent-text", "--err-text"] {
            let fg = eval(&format!("var({text})"), theme, 0.0);
            check.pair(&format!("{text} on --bg-sunken"), theme, fg, bg, AA_TEXT);
        }
    }
    check.done();
}

#[test]
fn a_wait_and_a_tone_keep_their_contrast() {
    // a wait's countdown and bar, and a stat's toned value on a flat cell
    let mut check = Check(Vec::new());
    for theme in THEMES {
        let countdown = eval(&rule_value(".note.wait .countdown", "color"), theme, 0.0);
        let bar = eval(&rule_value(".note.wait", "border-left-color"), theme, 0.0);
        let flat = eval(&rule_value(".stat.flat", "background"), theme, 0.0);
        for (ground, bg) in grounds(theme) {
            let glass = eval("var(--glass-strong)", theme, 0.0).over(bg);
            let what = format!("a wait's countdown over {ground}");
            check.pair(&what, theme, countdown, glass, AA_TEXT);
            let what = format!("a wait's bar over {ground}");
            check.pair(&what, theme, bar, glass, AA_LARGE_OR_LINE);
        }
        for rule in [".stat.ok .value", ".stat.warn .value", ".stat.err .value"] {
            let fg = eval(&rule_value(rule, "color"), theme, 0.0);
            check.pair(&format!("{rule} on a flat cell"), theme, fg, flat, AA_TEXT);
        }
    }
    check.done();
}

#[test]
fn hue_tokens_meet_aa_over_the_whole_hue_range() {
    let mut check = Check(Vec::new());
    for theme in THEMES {
        let status_grounds = status_grounds(theme);
        for h in 0..360 {
            let hue = f64::from(h);
            let at = |v: &str| eval(v, theme, hue);
            // a .badge.hue, plain or outlined, wherever a badge can stand
            for (ground, bg) in &status_grounds {
                for rule in [".badge.hue", ".badge.outline"] {
                    check.pair(
                        &format!("--hue-text {h} on {rule} over {ground}"),
                        theme,
                        at(&rule_value(".badge.hue", "color")),
                        at(&rule_value(rule, "background")).over(*bg),
                        AA_TEXT,
                    );
                }
            }
            for (ground, bg) in grounds(theme) {
                // words in the hue: on the page, on a slot's wash
                let wash = at("var(--hue-wash)");
                let text = at("var(--hue-text)");
                check.pair(
                    &format!("--hue-text {h} on {ground}"),
                    theme,
                    text,
                    bg,
                    AA_TEXT,
                );
                check.pair(
                    &format!("--hue-text {h} on --hue-wash"),
                    theme,
                    text,
                    wash,
                    AA_TEXT,
                );
                // a line, a bar or a dot in the hue
                check.pair(
                    &format!("--hue-ink {h} on {ground}"),
                    theme,
                    at("var(--hue-ink)"),
                    bg,
                    AA_LARGE_OR_LINE,
                );
            }
            // a slot's bar on its own wash (the wash paints under the border)
            check.pair(
                &format!("--hue-ink {h} on --hue-wash"),
                theme,
                at("var(--hue-ink)"),
                at("var(--hue-wash)"),
                AA_LARGE_OR_LINE,
            );
            // a slot: its title and its second line on its fill
            for fill in ["--hue-wash", "--hue-soft"] {
                let bg = at(&format!("var({fill})"));
                for text in ["--text", "--text-soft"] {
                    check.pair(
                        &format!("{text} on {fill} {h}"),
                        theme,
                        at(&format!("var({text})")),
                        bg,
                        AA_TEXT,
                    );
                }
            }
            // a tile icon's or login mark's letter: large text on its tint
            let mark_bg = at("var(--mark-bg)");
            let mark_ink = at("var(--mark-ink)");
            check.pair(
                &format!("--mark-ink on --mark-bg {h}"),
                theme,
                mark_ink,
                mark_bg,
                AA_LARGE_OR_LINE,
            );
        }
    }
    check.done();
}

#[test]
fn the_contrast_check_catches_a_failing_pair() {
    // the known WCAG figures: black on white 21:1, #767676 on white 4.54:1
    let white = Rgba(1.0, 1.0, 1.0, 1.0);
    assert!((contrast(Rgba(0.0, 0.0, 0.0, 1.0), white) - 21.0).abs() < 1e-9);
    let grey = eval("#767676", Theme::Light, 0.0);
    assert!((contrast(grey, white) - 4.54).abs() < 0.01);
    // the old light --hue-text at hue 60 fails on white
    let old = eval(
        "light-dark(hsl(var(--hue, 220) 55% 34%), #000000)",
        Theme::Light,
        60.0,
    );
    assert!(contrast(old, white) < AA_TEXT);
}

/// A declaration's value in the first rule whose selector is `selector`, if
/// the rule sets it.
fn rule_value_opt(selector: &str, property: &str) -> Option<String> {
    let head = format!("\n{selector} {{");
    let start = CSS.find(&head)? + head.len();
    let body = &CSS[start..start + CSS[start..].find('}')?];
    body.split(';')
        .filter_map(|d| d.split_once(':'))
        .find(|(name, _)| name.trim() == property)
        .map(|(_, value)| value.trim().to_owned())
}

#[test]
fn words_on_a_vivid_fill_meet_aa() {
    // --on-fill on each fill it is drawn on, read from the rules: a count and
    // a danger button and an avatar's initials (on the --accent
    // fallback, the sheet's own fill when an app sets neither --avatar-bg nor
    // --brand) are words, and a done step's ✓ is a small glyph: all 4.5:1
    let mut check = Check(Vec::new());
    let count_ink = rule_value("nav.tabs .count", "color");
    let badge_ink = rule_value(".nav-badge", "color");
    for theme in THEMES {
        for (what, ink, fill) in [
            (
                "a tab's count",
                &count_ink,
                rule_value("nav.tabs .count", "background"),
            ),
            (
                "a tab's .ask count",
                &count_ink,
                rule_value("nav.tabs .count.ask", "background"),
            ),
            (
                "a sidebar badge",
                &badge_ink,
                rule_value(".nav-badge", "background"),
            ),
            (
                "a sidebar .ask badge",
                &badge_ink,
                rule_value(".nav-badge.ask", "background"),
            ),
            (
                "a danger button",
                &rule_value(".btn.danger", "color"),
                rule_value(".btn.danger", "background"),
            ),
            (
                "a done step's mark",
                &rule_value(".checklist .n.done", "color"),
                rule_value(".checklist .n.done", "background"),
            ),
            (
                "an avatar's initials on the accent",
                &rule_value(".avatar", "color"),
                rule_value(".avatar", "background"),
            ),
            (
                "a photo tile icon's initials on the accent",
                &rule_value(".tile .tile-icon.photo", "color"),
                rule_value(".tile .tile-icon.photo", "background"),
            ),
        ] {
            let fill = eval(&fill, theme, 0.0);
            check.pair(what, theme, eval(ink, theme, 0.0), fill, AA_TEXT);
        }
    }
    check.done();
}

#[test]
fn the_current_page_and_the_mood_ring_keep_their_contrast_on_the_fallbacks() {
    // Pairs drawn on a `var(app-token, fallback)` paint, checked on the
    // fallback an app gets when it sets none of the tokens: the current
    // page's words (4.5:1) and icon (3:1) on its wash, its bar (3:1) on each
    // ground the sidebar can sit on, and the avatar's mood ring (3:1) against
    // the --surface gap that rings it, in every size.
    let mut check = Check(Vec::new());
    let current = ".nav-link[aria-current=\"page\"]";
    let wash = rule_value(current, "background");
    let words = rule_value(current, "color");
    let icon = rule_value(&format!("{current} svg.icon"), "color");
    let bar = rule_value(&format!("{current}::before"), "background");
    let rings: Vec<(&str, String)> = [".avatar", ".avatar.lg", ".avatar.sm"]
        .into_iter()
        .map(|rule| {
            let shadow = rule_value(rule, "box-shadow");
            let (gap, ring) = shadow.split_once(", ").expect("a gap and a ring");
            assert!(gap.ends_with("var(--surface)"), "{rule}'s gap is {gap}");
            let ring = &ring[ring.find("var(").expect("a ring colour")..];
            (rule, ring.to_owned())
        })
        .collect();
    for theme in THEMES {
        for (ground, bg) in grounds(theme) {
            let fill = eval(&wash, theme, 0.0).over(bg);
            check.pair(
                &format!("the current page's words on its wash over {ground}"),
                theme,
                eval(&words, theme, 0.0),
                fill,
                AA_TEXT,
            );
            check.pair(
                &format!("the current page's icon on its wash over {ground}"),
                theme,
                eval(&icon, theme, 0.0),
                fill,
                AA_LARGE_OR_LINE,
            );
            check.pair(
                &format!("the current page's bar on {ground}"),
                theme,
                eval(&bar, theme, 0.0),
                bg,
                AA_LARGE_OR_LINE,
            );
        }
        let surface = eval("var(--surface)", theme, 0.0);
        for (rule, ring) in &rings {
            check.pair(
                &format!("{rule}'s mood ring on its --surface gap"),
                theme,
                eval(ring, theme, 0.0),
                surface,
                AA_LARGE_OR_LINE,
            );
        }
    }
    check.done();
}

#[test]
fn a_placeholder_meets_aa_in_its_field() {
    // a placeholder is words: its colour at its opacity, on the input's own
    // surface and on a read-only one
    let mut check = Check(Vec::new());
    let rule = ".input::placeholder";
    let colour = rule_value(rule, "color");
    let opacity: f64 = rule_value_opt(rule, "opacity").map_or(1.0, |o| o.parse().unwrap());
    for theme in THEMES {
        let mut fg = eval(&colour, theme, 0.0);
        fg.3 *= opacity;
        for field in [
            rule_value(".input", "background"),
            rule_value(".input[readonly]", "background"),
        ] {
            let bg = eval(&field, theme, 0.0);
            check.pair(&format!("a placeholder on {field}"), theme, fg, bg, AA_TEXT);
        }
    }
    check.done();
}

#[test]
fn status_marks_and_input_edges_meet_3_to_1() {
    // a status dot and an input's border, read from their rules: the input on
    // every surface, the dot on every ground it can be drawn on, bare (a .dot.sm
    // has no ring) and against its ring; table rules and buttons keep the
    // lighter --line-strong
    let mut check = Check(Vec::new());
    for (rule, property) in [
        (".dot.ok", "background"),
        (".dot.warn", "background"),
        (".dot.err", "background"),
        (".dot.info", "background"),
        (".dot.ask", "background"),
        (".input", "border"),
    ] {
        let value = rule_value(rule, property);
        let colour = &value[value.find("var(").expect("a token")..];
        for theme in THEMES {
            let grounds = if rule.starts_with(".dot") {
                status_grounds(theme)
            } else {
                grounds(theme)
                    .into_iter()
                    .map(|(ground, bg)| (ground.to_owned(), bg))
                    .collect()
            };
            for (ground, bg) in grounds {
                let what = format!("{rule}'s {property} on {ground}");
                let fg = eval(colour, theme, 0.0);
                // the one ground left out: a ringless dot in a selected row laid
                // straight on a confirm over a sheet. A table's home is a
                // .card.solid, there too, and a confirm holds a sentence
                if ground != "a selected row on a confirm over two scrims" {
                    check.pair(&what, theme, fg, bg, AA_LARGE_OR_LINE);
                }
                if rule.starts_with(".dot") {
                    let ring = eval(&ring_colour(rule), theme, 0.0).over(bg);
                    let what = format!("{rule} in its ring on {ground}");
                    check.pair(&what, theme, fg, ring, AA_LARGE_OR_LINE);
                }
            }
        }
    }
    check.done();
}

/// The colour of the ring a rule's box-shadow draws.
fn ring_colour(rule: &str) -> String {
    let shadow = rule_value(rule, "box-shadow");
    let start = shadow.find("color-mix(").expect("a tinted ring");
    shadow[start..].to_owned()
}

#[test]
fn a_focus_ring_meets_3_to_1() {
    // where the ring is the only sign of focus it is a solid accent line
    // (3:1 on every ground, and on a chosen choice's accent wash); the soft
    // --ring is kept for a field whose border also turns accent
    let mut check = Check(Vec::new());
    for rule in [
        ":focus-visible",
        ".check.pill:has(input:focus-visible)",
        ".swatches label:has(input:focus-visible)",
        ".choice label.option:has(input:focus-visible)",
    ] {
        let outline = rule_value(rule, "outline");
        let colour = outline.split_whitespace().last().unwrap().to_owned();
        let shadow = rule_value(
            ".segmented > label:has(input:focus-visible), .segmented > :focus-visible",
            "box-shadow",
        );
        let inset = shadow.split_whitespace().last().unwrap().to_owned();
        for theme in THEMES {
            for (ground, bg) in grounds(theme) {
                let soft = eval("var(--accent-soft)", theme, 0.0).over(bg);
                for (what, ink) in [(rule, &colour), ("a segmented choice's ring", &inset)] {
                    let fg = eval(ink, theme, 0.0);
                    check.pair(
                        &format!("{what} on {ground}"),
                        theme,
                        fg,
                        bg,
                        AA_LARGE_OR_LINE,
                    );
                    check.pair(
                        &format!("{what} on --accent-soft over {ground}"),
                        theme,
                        fg,
                        soft,
                        AA_LARGE_OR_LINE,
                    );
                }
            }
        }
    }
    check.done();
    for rule in CSS.split('}') {
        let Some((head, body)) = rule.rsplit_once('{') else {
            continue;
        };
        if body.contains("var(--ring)") {
            assert!(
                body.contains("border-color: var(--accent)"),
                "{} shows focus by --ring alone, which is under 3:1",
                head.trim()
            );
        }
    }
}

#[test]
fn a_progress_bar_shows_on_its_track() {
    let mut check = Check(Vec::new());
    let track = rule_value("progress.progress", "background");
    let bar = rule_value("progress.progress::-moz-progress-bar", "background");
    assert_eq!(
        bar,
        rule_value("progress.progress::-webkit-progress-value", "background")
    );
    for theme in THEMES {
        for (ground, bg) in grounds(theme) {
            let track = eval(&track, theme, 0.0).over(bg);
            let what = format!("a progress bar on its track over {ground}");
            check.pair(
                &what,
                theme,
                eval(&bar, theme, 0.0),
                track,
                AA_LARGE_OR_LINE,
            );
        }
    }
    check.done();
}

#[test]
fn the_second_surface_stands_apart() {
    // a state card, a choice form or a chip on --surface-2 must show both on
    // the page and on a solid card
    for theme in THEMES {
        let s2 = eval("var(--surface-2)", theme, 0.0);
        for ground in ["--bg", "--surface"] {
            let ratio = contrast(s2, eval(&format!("var({ground})"), theme, 0.0));
            assert!(ratio >= 1.04, "--surface-2 is lost on {ground}: {ratio:.3}");
        }
    }
}

#[test]
fn a_lamps_state_keeps_its_picked_ink() {
    // a lit lamp's ink is chosen for contrast against the lamp's own colour,
    // so nothing may fade it
    assert_eq!(rule_value_opt(".lamp .status", "opacity"), None);
}
