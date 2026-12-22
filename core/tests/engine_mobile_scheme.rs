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
    // Tab goes on past the ninth item, page by page, and from the last one back to item 0.
    let total = ty(&mut e, "aw\t").total as usize;
    for i in 2..total {
        let o = key(&mut e, Tab);
        assert_eq!((o.first as usize, o.selected), (i / 9 * 9, Some(i % 9)));
    }
    let o = key(&mut e, Tab);
    assert_eq!((o.first, o.selected), (0, Some(0)));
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
        assert!(o.first as usize + o.candidates.len() <= o.total as usize && !(o.preedit.is_empty() && !o.candidates.is_empty()));
        assert!(o.selected.is_some() || o.candidates.len() == o.total as usize);
    }
}

fn words(o: &Output) -> &[String] {
    &o.candidates
}

#[test]
fn mixed_input_sentences_and_prefixes() {
    use KeyKind::*;
    let mut e = engine(Layout::Standard);
    // A06: a finished syllable and an initial.
    assert!(words(&ty(&mut e, "au/6w")).iter().any(|w| w == "明天"));
    clear(&mut e);
    // A07: an initial with a tone takes only words whose first syllable has it, and shows the tone.
    let o = ty(&mut e, "a6w");
    assert_eq!(o.preedit, "ㄇˊㄊ");
    assert!(words(&o).iter().any(|w| w == "明天") && !words(&o).iter().any(|w| w == "每天"), "{:?}", words(&o));
    // Backspace takes the symbol, then the tone, then the initial.
    for left in ["ㄇˊ", "ㄇ", ""] {
        assert_eq!(key(&mut e, Backspace).preedit, left);
    }
    // A08 and A09: a sentence over all four, and the prefix stays in while the rest goes on.
    let o = ty(&mut e, "jaaw");
    assert_eq!(o.preedit, "ㄨㄇㄇㄊ");
    assert!(words(&o)[0].chars().count() == 4, "item 0 covers everything: {:?}", words(&o));
    let mut o = key(&mut e, Tab);
    let mut steps = 0;
    while words(&o)[o.selected.unwrap()] != "我們" {
        o = key(&mut e, Tab);
        steps += 1;
        assert!(steps < 45, "我們 is offered");
    }
    let o = key(&mut e, Space);
    assert_eq!((o.commit.as_str(), o.preedit.as_str()), ("", "我們ㄇㄊ"));
    let sent = format!("我們{}", words(&o)[0]);
    assert_eq!(key(&mut e, Space).commit, sent);
    // A15, A16: the grid opens on unfinished syllables with more than one row, and a digit picks in the row the selection is in.
    ty(&mut e, "aw");
    let o = key(&mut e, Down);
    assert_eq!((o.columns, o.first, o.selected), (9, 0, Some(0)));
    assert!(o.total > 9 && o.candidates.len() == (o.total as usize).min(45));
    let o = key(&mut e, Down);
    assert_eq!(o.selected, Some(9));
    let third = words(&o)[11].clone();
    assert_eq!(ty(&mut e, "3").commit, third);
}

/// The same keys give the same rows whether the spans were looked up before or not.
#[test]
fn the_span_cache_changes_no_row() {
    let (mut warm, seqs) = (engine(Layout::Standard), ["jaaw", "aw5j/", "wuaw", "gjawx", "a6wf"]);
    for s in seqs {
        ty(&mut warm, s);
        clear(&mut warm);
    }
    for s in seqs {
        let mut cold = engine(Layout::Standard);
        for c in s.chars() {
            let k = Key::ch(c, 0);
            assert!(warm.key(k).unwrap() == cold.key(Key::ch(c, 0)).unwrap(), "{s}");
        }
        clear(&mut warm);
    }
}

#[test]
fn the_vertical_list_moves_by_item_and_has_readings_and_the_wheel_turns_pages() {
    use KeyKind::*;
    let mut e = engine(Layout::Standard);
    ty(&mut e, "aw");
    assert!(!e.page(1).unwrap().unwrap().handled && e.mobile_reading(0).is_none());
    let total = key(&mut e, Tab).total as usize;
    let o = e.page(1).unwrap().unwrap();
    assert_eq!((o.handled, o.first, o.selected), (true, 9, Some(0)));
    let o = e.page(-1).unwrap().unwrap();
    assert_eq!(e.page(-1).unwrap().unwrap().first as usize, (total - 1) / 9 * 9);
    assert_eq!((o.first, o.selected), (0, Some(0)));
    clear(&mut e);
    e.set_candidate_vertical(true).unwrap();
    let o = ty(&mut e, "aw");
    assert_eq!(o.vertical, 2);
    let i = o.candidates.iter().position(|w| w == "明天").unwrap();
    assert_eq!(e.mobile_reading(i).as_deref(), Some("ㄇㄧㄥˊ ㄊㄧㄢ"));
    assert_eq!((key(&mut e, Down).selected, e.mobile_state()), (Some(0), MobileState::Selecting));
    assert_eq!((key(&mut e, Down).selected, key(&mut e, Down).selected, key(&mut e, Up).selected), (Some(1), Some(2), Some(1)));
    assert_eq!(key(&mut e, Space).commit, o.candidates[1]);
}

#[test]
fn the_space_setting_marks_the_first_tone_or_keeps_the_choice() {
    use KeyKind::*;
    let mut e = engine(Layout::Standard);
    // A23: the first Space is the first tone, the second one sends.
    e.set_space_behavior(1).unwrap().unwrap();
    let o = ty(&mut e, "a8 ");
    assert!(o.commit.is_empty() && o.preedit.chars().count() == 1);
    assert_eq!(key(&mut e, Space).commit, o.preedit);
    // A toned syllable, several units, or an initial that is no syllable: the first Space sends.
    for keys in ["au/6", "aw", "a"] {
        ty(&mut e, keys);
        assert!(!key(&mut e, Space).commit.is_empty(), "{keys}");
    }
    e.set_space_behavior(2).unwrap().unwrap();
    let first = ty(&mut e, "aw").candidates[0].clone();
    let o = key(&mut e, Space);
    assert_eq!((o.commit.as_str(), &o.preedit), ("", &first));
    let second = ty(&mut e, "aw\t").candidates[1].clone();
    assert!(key(&mut e, Space).commit.is_empty());
    assert_eq!(key(&mut e, Space).commit, format!("{first}{second}"));
}

#[test]
fn the_users_words_come_first_and_follow_the_decoded_text() {
    use KeyKind::*;
    let mut e = engine(Layout::Standard);
    let text = "\u{feff}# 說明\n冥添\tㄇㄧㄥˊ ㄊㄧㄢ\t備註\r\n#埋恬\tㄇㄞˊ ㄊㄧㄢˊ\n少一個\tㄕㄠˇ\nabc\tㄅ ㄆ ㄇ\n\n";
    assert_eq!(e.set_user_words(text), 1);
    assert_eq!(ty(&mut e, "aw").candidates[0], "冥添");
    assert_eq!(key(&mut e, Space).commit, "冥添");
    let o = ty(&mut e, "au/6wu0'");
    assert_eq!((o.candidates[0].as_str(), o.candidates[1].as_str()), ("明天", "冥添"));
    clear(&mut e);
    assert_eq!(ty(&mut e, "a3w").candidates.iter().filter(|w| *w == "冥添").count(), 0);
    clear(&mut e);
    assert_eq!(e.set_user_words(""), 0);
    assert!(!ty(&mut e, "aw").candidates.iter().any(|w| w == "冥添"));
}

/// What is shown is what is sent: every item of every list, sentences and the user's words too. An item over the first units only stays in.
#[test]
fn every_item_is_sent_as_it_is_shown() {
    use KeyKind::*;
    let mut e = engine(Layout::Standard);
    assert_eq!(e.set_user_words("冥添\tㄇㄧㄥˊ ㄊㄧㄢ\n我門\tㄨㄛˇ ㄇㄣˊ"), 2);
    let mut sentences = 0;
    for keys in ["a", "aw", "jaaw", "aw5j/", "wuaw", "a6wf", "gjawx", "jaawfx", "2k", "y9u."] {
        let total = {
            ty(&mut e, keys);
            let t = key(&mut e, Tab).total as usize;
            clear(&mut e);
            t
        };
        for i in 0..total {
            let units = {
                ty(&mut e, keys);
                e.pending_units().len()
            };
            let mut o = key(&mut e, Tab);
            while o.first as usize + o.selected.unwrap() != i.min(total - 1) {
                o = key(&mut e, Tab);
            }
            let shown = o.candidates[o.selected.unwrap()].clone();
            let o = key(&mut e, Space);
            if o.commit.is_empty() {
                assert!(o.preedit.starts_with(&shown) && shown.chars().count() < units, "{keys} item {i}: {shown} left {}", o.preedit);
                clear(&mut e);
            } else {
                assert_eq!(o.commit, shown, "{keys} item {i}");
                sentences += usize::from(units > 2);
            }
        }
    }
    assert!(sentences > 10);
}

/// docs/spec/mobile-scheme.md §10: the Pinyin layout under key scheme 3.
#[test]
fn pinyin_has_the_same_states_and_keys() {
    use KeyKind::*;
    let mut e = engine(Layout::Pinyin);
    let o = ty(&mut e, "mingtian");
    let row = o.candidates.clone();
    assert!(row.len() > 2 && row[0] == "明天", "{row:?}");
    assert_eq!((o.selected, e.mobile_state(), e.mobile_ui_state(), o.preedit.as_str()), (None, MobileState::Composing, 1, "mingtian"));
    let o = key(&mut e, Space);
    assert_eq!((o.commit.as_str(), o.preedit.as_str(), e.mobile_state()), ("明天", "", MobileState::Idle));
    assert!(!key(&mut e, Space).handled && !key(&mut e, Tab).handled && !key(&mut e, Enter).handled);

    // Initials alone, then Tab: one on, round to the first, back to S1; Backspace and Esc leave the selection and delete nothing.
    let row = ty(&mut e, "mt").candidates;
    assert!(row.iter().any(|w| w == "明天"), "{row:?}");
    assert_eq!(key(&mut e, Tab).selected, Some(1));
    assert_eq!((shift(&mut e, Tab).selected, shift(&mut e, Tab).selected), (Some(0), None));
    for back in [Backspace, Esc] {
        key(&mut e, Tab);
        let o = key(&mut e, back);
        assert_eq!((o.selected, o.preedit.as_str()), (None, "mt"));
    }
    assert_eq!(key(&mut e, Backspace).preedit, "m");
    assert_eq!(e.key(Key::ch('t', 0)).unwrap().candidates, row);
    let total = e.key(Key::ch('t', 0)).unwrap().total as usize;
    key(&mut e, Backspace);
    assert!(total > 0);

    // ↓ opens the grid, ↑ on its first row closes it; a letter goes on typing.
    let o = key(&mut e, Down);
    assert_eq!((o.selected, o.columns, e.mobile_state()), (Some(0), 9, MobileState::Expanded));
    assert_eq!((key(&mut e, Up).columns, e.mobile_state()), (0, MobileState::Selecting));
    let o = ty(&mut e, "j");
    assert_eq!((o.selected, o.preedit.as_str()), (None, "mtj"));
    assert!(key(&mut e, Esc).preedit.is_empty());

    // Enter in S1 sends the letters; in S2 the choice stays in, and Space then sends it.
    ty(&mut e, "mt");
    assert_eq!(key(&mut e, Enter).commit, "mt");
    let want = ty(&mut e, "mingtian\t").candidates[1].clone();
    let o = key(&mut e, Enter);
    assert!(o.commit.is_empty() && o.preedit.starts_with(&want), "{} {want}", o.preedit);
    while e.mobile_state() != MobileState::Idle {
        key(&mut e, Space);
    }

    // Punctuation sends what is preselected, or highlighted, in front of the mark; digits pick at once.
    ty(&mut e, "mingtian");
    assert_eq!(e.key(Key::ch(',', 0)).unwrap().commit, "明天，");
    let w = ty(&mut e, "nihao\t").candidates[1].clone();
    let o = e.key(Key::ch(',', 0)).unwrap();
    assert!(o.commit.starts_with(&w) && o.commit.ends_with('，') && o.preedit.is_empty(), "{} {w}", o.commit);
    ty(&mut e, "nihao\t");
    assert_eq!(e.key(Key::ch('1', 0)).unwrap().commit, "你好");
}

/// A word over the first syllables only goes in as text; the rest is looked up again, and Esc drops the rest before the text.
#[test]
fn a_pinyin_prefix_stays_until_the_rest_is_chosen() {
    let mut e = engine(Layout::Pinyin);
    let o = ty(&mut e, "mingtianjian");
    let i = o.candidates.iter().position(|w| w == "明天").expect("a word over the first two syllables");
    let o = e.pick(i).unwrap().unwrap();
    assert!(o.commit.is_empty() && o.preedit == "明天jian" && o.selected.is_none(), "{}", o.preedit);
    assert_eq!(key(&mut e, KeyKind::Esc).preedit, "明天");
    assert_eq!(key(&mut e, KeyKind::Space).commit, "明天");
}

/// Any keys in any order: never a panic, always a highlight inside the window, and Space sends what the row shows.
#[test]
fn random_pinyin_keys_hold_the_invariants() {
    let mut e = engine(Layout::Pinyin);
    let mut x = 0x2545_f491_4f6c_dd1du64;
    let special = [KeyKind::Space, KeyKind::Tab, KeyKind::Down, KeyKind::Up, KeyKind::Left, KeyKind::Right, KeyKind::Enter, KeyKind::Backspace, KeyKind::Esc];
    for n in 0..4000 {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        let before = e.mobile_state();
        let o = match x % 10 {
            0..=5 => e.key(Key::ch(b"aeiounghzsjxtm'"[(x >> 8) as usize % 15] as char, 0)).unwrap(),
            6 => e.key(Key::ch(b"123-=,`"[(x >> 8) as usize % 7] as char, 0)).unwrap(),
            _ => key(&mut e, special[(x >> 8) as usize % 9]),
        };
        assert!(o.selected.is_none_or(|s| s < o.candidates.len()), "key {n}");
        assert!(o.candidates.len() <= 45 && (o.columns == 0 || o.columns == 9), "key {n}");
        assert!(o.handled || before == MobileState::Idle || !o.commit.is_empty(), "key {n}");
        if e.mobile_state() == MobileState::Idle {
            assert!(o.preedit.is_empty() && o.candidates.is_empty(), "key {n}");
        }
    }
}

/// Types an English word the way the shell sends it: the letters that may open one carry `MOD_ENGLISH`.
fn en(e: &mut Engine, s: &str) -> Output {
    let mut o = None;
    for c in s.chars() {
        let m = if c.is_ascii_uppercase() { MOD_SHIFT } else { 0 };
        o = Some(match c {
            ' ' => key(e, KeyKind::Space),
            '\t' => key(e, KeyKind::Tab),
            c => e.key(Key::ch(c.to_ascii_lowercase(), m | MOD_ENGLISH)).unwrap(),
        });
    }
    o.unwrap()
}

/// docs/spec/mobile-scheme.md §11, on every layout.
#[test]
fn english_words_have_candidates_and_space_never_changes_the_word() {
    use KeyKind::*;
    for layout in [Layout::Standard, Layout::Eten, Layout::Flypy, Layout::Pinyin] {
        let mut e = engine(layout);
        let o = en(&mut e, "tomor");
        assert_eq!((o.candidates[0].as_str(), o.candidates[1].as_str(), o.selected, e.mobile_ui_state()), ("tomor", "tomorrow", None, 1));
        assert_eq!(key(&mut e, Space).commit, "tomor ");
        assert_eq!(e.mobile_state(), MobileState::Idle);
        // Tab chooses, Space ends the word; a digit and Enter keep it in, so that punctuation follows without a space.
        assert_eq!(en(&mut e, "tomor\t").selected, Some(1));
        assert_eq!(key(&mut e, Space).commit, "tomorrow ");
        en(&mut e, "tomor\t");
        let o = e.key(Key::ch('2', 0)).unwrap();
        assert!(o.commit.is_empty() && o.preedit == "tomorrow" && o.selected.is_none());
        assert_eq!(e.key(Key::ch('.', 0)).unwrap().commit, "tomorrow.");
        en(&mut e, "tomor\t");
        assert_eq!(key(&mut e, Enter).preedit, "tomorrow");
        // Enter with nothing highlighted goes on to the app after the word.
        let o = key(&mut e, Enter);
        assert_eq!((o.handled, o.commit.as_str()), (false, "tomorrow"));
        // Capitals, shifted marks, digits, an apostrophe inside a word.
        assert_eq!(en(&mut e, "Tomor").candidates[1], "Tomorrow");
        assert_eq!(e.key(Key::ch('1', MOD_SHIFT)).unwrap().commit, "Tomor!");
        en(&mut e, "abc");
        assert_eq!(e.key(Key::ch('1', 0)).unwrap().commit, "abc1");
        en(&mut e, "don");
        e.key(Key::ch('\'', 0)).unwrap();
        assert_eq!(e.key(Key::ch('t', 0)).unwrap().preedit, "don't");
        // The switch to Chinese and a commit from outside send the letters; a discard drops them.
        assert_eq!(e.set_ascii(false).unwrap().commit, "don't");
        en(&mut e, "ab");
        assert_eq!(e.reset(ResetMode::Commit).commit, "ab");
        en(&mut e, "ab");
        assert_eq!(e.reset(ResetMode::Discard).commit, "");
        assert_eq!(e.mobile_state(), MobileState::Idle);
        // Esc leaves the word and closes the row; Backspace to nothing sends nothing.
        en(&mut e, "ab");
        assert_eq!((key(&mut e, Esc).commit.as_str(), e.mobile_state()), ("ab", MobileState::Idle));
        en(&mut e, "a");
        assert_eq!((key(&mut e, Backspace).commit.as_str(), e.mobile_state()), ("", MobileState::Idle));
        // The word in front decides what comes first; a digit that opens nothing passes through.
        e.set_left_context("Well, thank ");
        assert_eq!(en(&mut e, "y").candidates[1], "you");
        key(&mut e, Esc);
        assert!(!e.key(Key::ch('7', MOD_ENGLISH)).unwrap().handled);
        // The mouse chooses, the grid opens, and Chinese is typed as before afterwards.
        let o = en(&mut e, "con");
        assert_eq!(e.pick(2).unwrap().unwrap().preedit, o.candidates[2]);
        assert_eq!(key(&mut e, Down).columns, 9);
        clear(&mut e);
    }
    let mut e = engine(Layout::Pinyin);
    en(&mut e, "hello ");
    assert_eq!(ty(&mut e, "nihao ").commit, "你好");
    // MOD_ENGLISH inside a Chinese composition means nothing.
    ty(&mut e, "ni");
    assert_eq!(e.key(Key::ch('h', MOD_ENGLISH)).unwrap().preedit, "nih");
}

/// Any keys in any order: what is sent plus what is open is what was typed or chosen, and nothing is lost.
#[test]
fn random_english_keys_hold_the_invariants() {
    let mut e = engine(Layout::Standard);
    let mut x = 0x9e37_79b9_7f4a_7c15u64;
    let special = [KeyKind::Space, KeyKind::Tab, KeyKind::Down, KeyKind::Up, KeyKind::Left, KeyKind::Right, KeyKind::Enter, KeyKind::Backspace, KeyKind::Esc];
    let mut open = String::new();
    for n in 0..20_000 {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        let o = if x % 10 < 7 {
            let c = b"etaoinshrdlu'12.,"[(x >> 8) as usize % 17] as char;
            e.key(Key::ch(c, MOD_ENGLISH | u32::from(x >> 20 & 7 == 0))).unwrap()
        } else {
            key(&mut e, special[(x >> 8) as usize % 9])
        };
        assert!(o.selected.is_none_or(|s| s < o.candidates.len()) && o.candidates.len() <= 45, "key {n}");
        assert!(open.is_empty() || o.preedit.len() + o.commit.len() + 1 >= open.len().min(1), "key {n}");
        assert_eq!(o.preedit.is_empty(), e.mobile_state() == MobileState::Idle, "key {n}");
        if !o.handled {
            assert!(o.preedit.is_empty(), "key {n}: a key passed on leaves nothing open");
        }
        open = o.preedit;
    }
}

/// docs/spec/mobile-scheme.md §4: the Ctrl marks of Microsoft Bopomofo, idle, with a word open and with an item chosen; other Ctrl keys are the app's.
#[test]
fn the_ctrl_marks_of_microsoft_bopomofo_work() {
    const CTRL: u32 = 2;
    let marks = [(',', CTRL, '，'), ('.', CTRL, '。'), (';', CTRL, '；'), ('\'', CTRL, '、'), ('[', CTRL, '【'), (']', CTRL, '】'), ('1', CTRL | 1, '！'), ('/', CTRL | 1, '？'), (';', CTRL | 1, '：')];
    for (layout, open) in [(Layout::Standard, "aw"), (Layout::Pinyin, "mingtian")] {
        let mut e = engine(layout);
        for (ch, m, mark) in marks {
            assert_eq!(e.key(Key::ch(ch, m)).unwrap().commit, mark.to_string(), "{open} idle {ch}");
            let first = ty(&mut e, open).candidates[0].clone();
            assert_eq!(e.key(Key::ch(ch, m)).unwrap().commit, format!("{first}{mark}"), "{open} open {ch}");
            ty(&mut e, open);
            let o = key(&mut e, KeyKind::Tab);
            let second = o.candidates[o.selected.unwrap()].clone();
            assert_eq!(e.key(Key::ch(ch, m)).unwrap().commit, format!("{second}{mark}"), "{open} chosen {ch}");
        }
        assert!(!e.key(Key::ch('c', CTRL)).unwrap().handled);
        ty(&mut e, open);
        let o = e.key(Key::ch('c', CTRL)).unwrap();
        assert!(o.commit.is_empty() && !o.preedit.is_empty(), "{open}: Ctrl+C leaves the word open");
        clear(&mut e);
    }
}

/// Ctrl+' is what a Mac punctuation program makes of both the first-tone key and the key of 、.
#[test]
fn ctrl_quote_is_the_first_tone_after_a_whole_syllable() {
    let mut e = engine(Layout::Standard);
    let quote = |e: &mut Engine| e.key(Key::ch('\'', 2)).unwrap();
    ty(&mut e, "au/6wu0");
    let o = quote(&mut e);
    assert_eq!((o.commit.as_str(), o.candidates[0].as_str()), ("", "明天"));
    assert_eq!(quote(&mut e).commit, "明天、");
    let first = ty(&mut e, "aw").candidates[0].clone();
    assert_eq!(quote(&mut e).commit, format!("{first}、"));
    let o = ty(&mut e, "wu0\t");
    let chosen = o.candidates[o.selected.unwrap()].clone();
    assert_eq!(quote(&mut e).commit, format!("{chosen}、"));
    assert_eq!(quote(&mut e).commit, "、");
}

/// docs/spec/mobile-scheme.md §5: the small model orders what nobody chose before by the text in front; a choice stays first, and the items are the
/// same ones as without it.
#[test]
fn the_text_in_front_orders_the_words() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let mut e = engine(Layout::Standard);
    e.load_tinylm(&root.join("data/lm/tinylm.sjtl")).unwrap();
    let row = |e: &mut Engine, left: &str, keys: &str| {
        e.reset(ResetMode::Discard);
        e.set_left_context(left);
        ty(e, keys).candidates
    };
    let plain: Vec<Vec<String>> = ["aw", "au/wu0", "jaaw"].iter().map(|k| row(&mut e, "他說後天不行，那就改成", k)).collect();
    e.set_rerank(true).unwrap();
    for pool in [None, core::tinylm::rowpool::get_or_build()] {
        e.set_rerank_pool(pool);
        let ranked: Vec<Vec<String>> = ["aw", "au/wu0", "jaaw"].iter().map(|k| row(&mut e, "他說後天不行，那就改成", k)).collect();
        assert_eq!(ranked[0][0], "明天");
        let sorted = |v: &[String]| { let mut v = v.to_vec(); v.sort(); v };
        assert_eq!(sorted(&plain[0]), sorted(&ranked[0]), "one word over two initials: the same nine");
        assert!(ranked[2].len() > 1);
    }
    // Chosen once by hand: first, whatever the model thinks.
    e.set_learning(true);
    let word = plain[0].last().unwrap().clone();
    let o = { e.reset(ResetMode::Discard); e.set_left_context("他說後天不行，那就改成"); ty(&mut e, "aw") };
    let at = o.candidates.iter().position(|w| *w == word).unwrap();
    e.pick(at).unwrap().unwrap();
    assert_eq!(row(&mut e, "他說後天不行，那就改成", "aw")[0], word);
    // Off with the setting.
    e.set_rerank(false).unwrap();
    assert_eq!(row(&mut e, "他說後天不行，那就改成", "au/wu0"), plain[1]);
}

/// docs/spec/mobile-scheme.md §3: while one character is typed, the characters come first and the words that go on past it follow them, also a word
/// that was chosen before.
#[test]
fn one_typed_character_lists_characters_before_longer_words() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let one = |w: &String| w.chars().count() == 1;
    for model in [false, true] {
        let mut e = engine(Layout::Standard);
        e.load_tinylm(&root.join("data/lm/tinylm.sjtl")).unwrap();
        e.set_rerank(model).unwrap();
        // ㄒ, ㄒㄧㄢ, ㄒㄧㄢˋ, ㄨㄛ, ㄇˊ
        for keys in ["v", "vu0", "vu04", "ji", "a6"] {
            for left in ["", "選字會出"] {
                e.reset(ResetMode::Discard);
                e.set_left_context(left);
                let row = ty(&mut e, keys).candidates;
                assert!(row.len() == 9 && row.iter().all(one), "{keys} {left}: {row:?}");
                // The longer words are still on the list, after every character of the row.
                let all = key(&mut e, KeyKind::Down).candidates;
                if keys == "vu0" {
                    assert!(all.iter().any(|w| w == "現在"), "{all:?}");
                }
            }
        }
        // Two characters typed: a word over both comes first, as before.
        e.reset(ResetMode::Discard);
        assert_eq!(ty(&mut e, "vu0y").candidates[0].chars().count(), 2);
        // A finished syllable in front and one initial: the word over both, then the characters for the initial.
        e.reset(ResetMode::Discard);
        let row = ty(&mut e, "au/6w").candidates;
        assert!(row[0] == "明天" && row[1..].iter().all(one), "{row:?}");
    }
    // Chosen before, a longer word still waits for its second character.
    let mut e = engine(Layout::Standard);
    e.set_learning(true);
    for _ in 0..3 {
        let all = { ty(&mut e, "vu0"); key(&mut e, KeyKind::Down) };
        let at = all.candidates.iter().position(|w| w == "現在").unwrap();
        assert_eq!(e.pick(at).unwrap().unwrap().commit, "現在");
        e.reset(ResetMode::Discard);
    }
    assert!(one(&ty(&mut e, "vu0").candidates[0]));
}
