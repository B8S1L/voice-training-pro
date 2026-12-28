//! Reading passages and drills for voice practice.

pub const PASSAGES: [(&str, &str); 3] = [
    ("Morning Market", "Early on Thursday morning, the village square fills with chatter. Bakers carry warm loaves of rye and oat bread, while farmers arrange peaches, plums, and bright green beans along wooden tables. A gentle breeze moves through the awnings, and the smell of fresh coffee drifts past the flower stall. Children laugh as they chase pigeons around the old stone fountain. By noon the crowd thins, the vendors count their coins, and the square grows quiet again under the warm summer sun."),
    ("The Lighthouse", "At the edge of a rocky coast stands a white lighthouse with a red door. Each evening the keeper climbs the winding stairs, checks the lamp, and watches the tide roll in. When fog gathers over the bay, a deep horn sounds across the water to guide fishing boats safely home. Gulls circle above the waves, and sailors on the distant shore see the steady beam sweep through the dark. The keeper writes a short note in the logbook, pours a cup of tea, and waits patiently for the first light of dawn."),
    ("North Wind & Sun", "The North Wind and the Sun were disputing which was the stronger, when a traveller came along wrapped in a warm cloak. They agreed that the one who first succeeded in making the traveller take his cloak off should be considered stronger than the other. Then the North Wind blew as hard as he could, but the more he blew the more closely did the traveller fold his cloak around him; and at last the North Wind gave up the attempt. Then the Sun shined out warmly, and immediately the traveller took off his cloak. And so the North Wind was obliged to confess that the Sun was the stronger of the two."),
];

pub const DRILLS: [(&str, &str); 3] = [
    ("Warm-up", "1. Breathe low and slow for four counts, then release on a soft \"sss\" for eight.\n2. Hum gently on \"mmm\" at a comfortable pitch. Feel the buzz around your lips and nose.\n3. Do easy lip trills for ten seconds, keeping the sound light and steady.\n4. Count from one to ten on a single relaxed breath.\n5. Repeat the hum, opening into \"mmm-ah\" without pushing."),
    ("Pitch Glides", "1. Start low on \"oo\" and glide smoothly up toward your target range, then back down.\n2. Repeat the glide on \"ng\" as in \"sing\", keeping the volume even.\n3. Step through three notes inside your target band and hold each for two seconds.\n4. Say \"hello?\" with a rising end, then \"hello.\" with a falling end.\n5. Finish by holding the middle of your target band for five seconds."),
    ("Resonance", "1. Whisper \"hee\" and \"haw\" slowly and notice how the space in your mouth changes.\n2. Voice \"ee – eh – ah – oh – oo\" on one steady pitch and watch the F1 and F2 markers move.\n3. Try a brighter \"ah\" with a slightly raised tongue, then a darker \"ah\" with a relaxed jaw.\n4. Speak \"many men make music\" while keeping the tone forward and easy.\n5. Read a sentence from a passage, holding the resonance you just found."),
];

pub const DRILL_STEPS: [&str; 3] = ["Read", "Hum", "Replay"];
pub const DRILL_CUES: [&str; 3] = ["Read the phrase aloud in your target voice.", "Hum the same melody and rhythm.", "Listen back and compare."];
pub const CUSTOM_PLACEHOLDER: &str = "Type or paste your own practice script here. It stays in memory for this session only.";

pub fn builtin(i: usize) -> Option<(&'static str, &'static str)> {
    PASSAGES.iter().chain(DRILLS.iter()).nth(i).map(|&(title, text)| (crate::i18n::trs(title), crate::i18n::trs(text)))
}

pub fn tab_title(i: usize) -> &'static str {
    builtin(i).map_or("Custom script", |p| p.0)
}

pub const TAB_COUNT: usize = 7;

fn strip_number(line: &str) -> &str {
    let digits = line.chars().take_while(|c| c.is_ascii_digit()).count();
    if digits > 0 {
        let rest = &line[digits..];
        if let Some(r) = rest.strip_prefix(['.', ')']) {
            return r.trim_start();
        }
    }
    line
}

/// Split a passage or drill into practice phrases.
pub fn split_phrases(text: &str) -> Vec<String> {
    let lines: Vec<&str> = text.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    if lines.len() > 1 {
        return lines.iter().map(|l| strip_number(l).to_string()).collect();
    }
    let Some(line) = lines.first() else { return Vec::new() };
    let mut out = Vec::new();
    let mut start = 0;
    let mut prev = ' ';
    for (i, c) in line.char_indices() {
        if c.is_whitespace() && matches!(prev, '.' | '!' | '?') {
            let part = line[start..i].trim();
            if !part.is_empty() {
                out.push(part.to_string());
            }
            start = i;
        }
        prev = c;
    }
    let tail = line[start..].trim();
    if !tail.is_empty() {
        out.push(tail.to_string());
    }
    out
}
