//! docs/spec/mobile-scheme.md: key scheme 3 on the real lexicon and model (data/lm/bigram.sjlm).
use core::engine::*;
use std::path::Path;

fn engine(layout: Layout) -> Engine {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let mut e = Engine::new(&root.join("data/lexicon"), layout).unwrap();
    e.load_lm(&root.join("data/lm/bigram.sjlm")).expect("data/lm/bigram.sjlm");
    e.set_abbreviation(true).unwrap();
    e.set_key_scheme(3).unwrap().unwrap();
    e
}

/// Types characters; ' ' is Space, '\t' Tab.
fn ty(e: &mut Engine, s: &str) -> Output {
    let mut o = None;
    for c in s.chars() {
        o = Some(match c {
            ' ' => key(e, KeyKind::Space),
            '\t' => key(e, KeyKind::Tab),
            c => e.key(Key::ch(c, 0)).unwrap(),
        });
    }
    o.unwrap()
}
fn key(e: &mut Engine, k: KeyKind) -> Output {
    e.key(Key::new(k)).unwrap()
}
fn shift(e: &mut Engine, k: KeyKind) -> Output {
    let mut x = Key::new(k);
    x.modifiers = MOD_SHIFT;
    e.key(x).unwrap()
}
fn clear(e: &mut Engine) {
    while e.mobile_state() != MobileState::Idle {
        key(e, KeyKind::Esc);
    }
}

#[test]
fn acceptance_a01_to_a05_and_the_key_table() {
    use KeyKind::*;
    let mut e = engine(Layout::Standard);
    // A01: two initials and Space send the preselected item, nothing else.
    let o = ty(&mut e, "aw");
    let row = o.candidates.clone();
    assert!(row.len() > 2 && row.iter().any(|w| w == "明天"), "{row:?}");
    assert_eq!((e.mobile_state(), e.mobile_preselected(), o.selected), (MobileState::Composing, Some(0), None));
    let o = key(&mut e, Space);
    assert_eq!((o.handled, o.commit.as_str(), o.preedit.as_str()), (true, row[0].as_str(), ""));
    assert_eq!(e.mobile_state(), MobileState::Idle);
    // A02: Tab goes to the second.
    assert_eq!(ty(&mut e, "aw\t").selected, Some(1));
    assert_eq!((e.mobile_state(), e.mobile_preselected()), (MobileState::Selecting, None));
    assert_eq!(key(&mut e, Space).commit, row[1]);
    // A03: one initial is not a first tone.
    let one = ty(&mut e, "a").candidates[0].clone();
    assert_eq!(key(&mut e, Space).commit, one);
    // A04: the first-tone key ends the syllable and sends nothing.
    let o = ty(&mut e, "a8'");
    assert!(o.commit.is_empty() && o.preedit.chars().count() == 1 && o.candidates[0] == o.preedit, "{:?}", o.preedit);
    // A05: full Zhuyin, Space sends what is shown.
    clear(&mut e);
    let o = ty(&mut e, "au/6wu0'");
    assert_eq!((o.preedit.as_str(), o.candidates[0].as_str()), ("明天", "明天"));
    assert_eq!(o.candidates.iter().filter(|w| *w == "明天").count(), 1);
    assert_eq!(key(&mut e, Space).commit, "明天");

    // S2: digits pick, Tab wraps, Shift+Tab and Esc go back, Backspace deletes nothing.
    ty(&mut e, "aw\t");
    assert_eq!(ty(&mut e, "3").commit, row[2]);
    ty(&mut e, "aw\t");
    for _ in 1..row.len() {
        key(&mut e, Tab);
    }
    assert_eq!(key(&mut e, Tab).selected, Some(1));
    assert_eq!(shift(&mut e, Tab).selected, Some(0));
    assert_eq!(shift(&mut e, Tab).selected, None);
    let shown = ty(&mut e, "\t").preedit;
    for back in [Esc, Backspace] {
        let o = key(&mut e, back);
        assert_eq!((o.selected, &o.preedit, e.mobile_state()), (None, &shown, MobileState::Composing));
        key(&mut e, Tab);
    }
    // A symbol in S2 goes on typing.
    let o = ty(&mut e, "d");
    assert_eq!((o.selected, o.preedit.chars().count()), (None, 3));
    clear(&mut e);
    // S3: opens with unfinished syllables, Up in the first row closes it and keeps the selection, then Esc.
    ty(&mut e, "aw");
    assert_eq!((key(&mut e, Down).selected, e.mobile_state()), (Some(0), MobileState::Expanded));
    assert_eq!((key(&mut e, Up).selected, e.mobile_state()), (Some(0), MobileState::Selecting));
    key(&mut e, Esc);
    // Enter: in S1 it sends the symbols, in S2 it only puts the item in.
    assert_eq!(key(&mut e, Enter).commit, "ㄇㄊ");
    ty(&mut e, "aw\t");
    let o = key(&mut e, Enter);
    assert_eq!((o.commit.as_str(), o.preedit.as_str()), ("", row[1].as_str()));
    assert_eq!(key(&mut e, Space).commit, row[1]);
    // A10: a mark sends the preselected item, then itself.
    ty(&mut e, "aw");
    let o = e.key(Key::ch(',', MOD_SHIFT)).unwrap();
    assert_eq!(o.commit, format!("{}，", row[0]));
    // Nothing composed: Space, Tab and the arrows are the app's.
    for k in [Space, Tab, Enter, Backspace, Esc, Left, Right, Up, Down] {
        assert!(!key(&mut e, k).handled);
    }
    // A click is the same as the digit.
    ty(&mut e, "aw");
    assert_eq!(e.pick(2).unwrap().unwrap().commit, row[2]);
    // Ctrl leaves the selection alone.
    ty(&mut e, "aw\t");
    let o = e.key(Key::ch('c', MOD_CONTROL)).unwrap();
    assert!(!o.handled && o.selected == Some(1));
}

#[test]
fn eten_has_its_first_tone_on_5_and_keeps_its_quote() {
    let mut e = engine(Layout::Eten);
    let (b, a) = (Layout::Eten.key_of_symbol('ㄅ').unwrap(), Layout::Eten.key_of_symbol('ㄚ').unwrap());
    let o = ty(&mut e, &format!("{b}{a}5"));
    assert!(o.commit.is_empty() && o.preedit.chars().count() == 1 && !o.preedit.contains('ㄅ'));
    clear(&mut e);
    assert_eq!(ty(&mut e, "'").preedit, "ㄘ");
}

/// Any key sequence: the state, the selection and the row agree, and text only leaves the composition through a commit, Esc or a deletion.
#[test]
fn random_keys_keep_the_state_consistent() {
    use KeyKind::*;
    let mut e = engine(Layout::Standard);
    let special = [Space, Tab, Enter, Esc, Backspace, Delete, Left, Right, Up, Down, Home, End, PageUp, PageDown];
    let mut x = 0x2545_f491_4f6c_dd1du64;
    for _ in 0..4000 {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        let before = e.mobile_state();
        let r = (x >> 20) as usize;
        let o = if r % 3 == 0 {
            let k = special[(r / 3) % special.len()];
            if r % 7 == 0 { shift(&mut e, k) } else { key(&mut e, k) }
        } else {
            let keys: Vec<char> = "1qaz2wsxedcrfv5tgbyhnujm8ik,9ol.0p;/-3467'".chars().collect();
            e.key(Key::ch(keys[(r / 3) % keys.len()], 0)).unwrap()
        };
        assert!(o.handled || (o.commit.is_empty() && before == e.mobile_state()));
        assert_eq!(o.preedit.is_empty(), e.mobile_state() == MobileState::Idle);
        if let Some(s) = o.selected {
            assert!(s < o.candidates.len() && e.mobile_state() as u8 >= 2);
        }
        assert!(o.candidates.len() == o.total as usize && !(o.preedit.is_empty() && !o.candidates.is_empty()));
    }
}
