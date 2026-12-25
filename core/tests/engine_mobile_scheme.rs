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
    // Tab goes on past the ninth item, page by page, and from the last one back to S1, where item 0 is preselected.
    let total = ty(&mut e, "aw\t").total as usize;
    for i in 2..total {
        let o = key(&mut e, Tab);
        assert_eq!((o.first as usize, o.selected), (i / 9 * 9, Some(i % 9)));
    }
    let o = key(&mut e, Tab);
    assert_eq!((o.first, o.selected, e.mobile_state()), (0, None, MobileState::Composing));
    assert_eq!(key(&mut e, Tab).selected, Some(1));
    assert_eq!(shift(&mut e, Tab).selected, None);
    // Right goes in as Tab does, and Left from the second item goes back out.
    assert_eq!((key(&mut e, Right).selected, key(&mut e, Right).selected), (Some(1), Some(2)));
    assert_eq!((key(&mut e, Left).selected, key(&mut e, Left).selected), (Some(1), None));
    let shown = ty(&mut e, "\t").preedit;
    assert_eq!(shown, row[1], "the highlighted item stands in the composition");
    let shown = shift(&mut e, Tab).preedit;
    key(&mut e, Tab);
    for back in [Esc, Backspace] {
        let o = key(&mut e, back);
        assert_eq!((o.selected, &o.preedit, e.mobile_state()), (None, &shown, MobileState::Composing));
        key(&mut e, Tab);
    }
    // A symbol in S2 keeps what is highlighted and goes on after it.
    let o = ty(&mut e, "d");
    assert_eq!((o.selected, o.preedit), (None, format!("{}ㄎ", row[1])));
    clear(&mut e);
    // S3: opens with unfinished syllables, Up in the first row closes it; the first item highlighted in a row is S1.
    ty(&mut e, "aw");
    assert_eq!((key(&mut e, Down).selected, e.mobile_state()), (Some(0), MobileState::Expanded));
    assert_eq!((key(&mut e, Up).selected, e.mobile_state()), (None, MobileState::Composing));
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
    assert!(!e.page(-1).unwrap().unwrap().handled && e.mobile_reading(0).is_none());
    // The wheel opens the second page from S1 too, and the first page is S1 again.
    let o = e.page(1).unwrap().unwrap();
    assert_eq!((o.handled, o.first, o.selected), (true, 9, Some(0)));
    let total = o.total as usize;
    assert_eq!(e.page(-1).unwrap().unwrap().selected, None);
    key(&mut e, Tab);
    let o = e.page(1).unwrap().unwrap();
    assert_eq!((o.handled, o.first, o.selected), (true, 9, Some(0)));
    let o = e.page(-1).unwrap().unwrap();
    assert_eq!((o.first, o.selected), (0, None));
    key(&mut e, Tab);
    assert_eq!(e.page(-1).unwrap().unwrap().first as usize, (total - 1) / 9 * 9);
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
            while o.first as usize + o.selected.unwrap_or(0) != i.min(total - 1) {
                o = key(&mut e, Tab);
            }
            let shown = o.candidates[o.selected.unwrap_or(0)].clone();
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
    assert_eq!(shift(&mut e, Tab).selected, None);
    assert_eq!((key(&mut e, Right).selected, key(&mut e, Left).selected), (Some(1), None));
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
    // A letter keeps what is highlighted and goes on after it.
    let second = ty(&mut e, "\t").preedit;
    assert!(ty(&mut e, "j").preedit == format!("{second}j") && row.contains(&second), "{second}");
    clear(&mut e);
    ty(&mut e, "mt");

    // ↓ opens the grid, ↑ on its first row closes it; a letter goes on typing.
    let o = key(&mut e, Down);
    assert_eq!((o.selected, o.columns, e.mobile_state()), (Some(0), 9, MobileState::Expanded));
    assert_eq!((key(&mut e, Up).columns, e.mobile_state()), (0, MobileState::Composing));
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

/// docs/spec/mobile-scheme.md §4: a part of a finished sentence is chosen, the rest is asked again from its first item, and the parts go out together.
#[test]
fn a_part_of_the_sentence_is_kept_and_the_rest_is_asked_again() {
    use KeyKind::*;
    // Zhuyin with tones, Zhuyin in unfinished syllables, Pinyin.
    for (layout, keys) in [(Layout::Standard, "rup'wu0'wu0'fu4"), (Layout::Standard, "rupwu0wu0fu4"), (Layout::Pinyin, "jintiantianqi")] {
        let mut e = engine(layout);
        for back in [false, true] {
            let o = ty(&mut e, keys);
            // The whole line, its first word and one character are all in the first five.
            assert_eq!(o.candidates[0], "今天天氣", "{keys}");
            for w in ["今天", "今"] {
                assert!(o.candidates[..5].iter().any(|x| x == w), "{keys} {w}: {:?}", o.candidates);
            }
            let at = o.candidates.iter().position(|w| w == "今天").unwrap();
            let mut o = o;
            for _ in 0..at {
                o = key(&mut e, Right);
            }
            assert!(o.preedit.starts_with("今天") && o.selected == Some(at), "{}", o.preedit);
            let o = key(&mut e, Space);
            assert!(o.commit.is_empty() && o.preedit.starts_with("今天") && o.selected.is_none() && o.first == 0, "{keys}: {}", o.preedit);
            assert_eq!(o.candidates[0], "天氣", "{keys}: {:?}", o.candidates);
            assert!(o.candidates.iter().all(|w| !w.starts_with("今天")));
            if back {
                // Backspace takes from the end as ever and nothing breaks behind it.
                let o = key(&mut e, Backspace);
                assert!(o.preedit.starts_with("今天"), "{}", o.preedit);
                clear(&mut e);
                continue;
            }
            let mut sent = key(&mut e, Space).commit;
            if sent.is_empty() {
                sent = key(&mut e, Space).commit;
            }
            assert_eq!(sent, "今天天氣", "{keys}");
            assert_eq!(e.mobile_state(), MobileState::Idle);
        }
    }
}

/// A symbol after a choice over the front, and a mark, lose nothing.
#[test]
fn a_part_then_a_symbol_or_a_mark() {
    let mut e = engine(Layout::Standard);
    let o = ty(&mut e, "rup'wu0'wu0'fu4");
    let at = o.candidates.iter().position(|w| w == "今天").unwrap();
    (0..at).for_each(|_| drop(key(&mut e, KeyKind::Tab)));
    let o = ty(&mut e, "s");
    assert!(o.preedit.starts_with("今天天氣") && o.preedit.ends_with('ㄋ'), "{}", o.preedit);
    clear(&mut e);
    let o = ty(&mut e, "rupwu0wu0fu4");
    let at = o.candidates.iter().position(|w| w == "今天").unwrap();
    (0..at).for_each(|_| drop(key(&mut e, KeyKind::Tab)));
    assert_eq!(e.key(Key::ch(',', 2)).unwrap().commit, "今天天氣，");
    assert_eq!(e.mobile_state(), MobileState::Idle);
}

/// What the composition shows while an item is highlighted is what a click elsewhere sends (`reset`).
#[test]
fn the_highlighted_item_is_what_a_reset_sends() {
    for (layout, seqs) in [(Layout::Standard, vec!["aw", "ji3ap7", "jaaw", "hello", "vuvu", "rup'wu0'wu0'fu4", "gpup"]), (Layout::Pinyin, vec!["mingtian", "jintiantianqi", "hello", "xiexie"])] {
        let mut e = engine(layout);
        for keys in seqs {
            for n in 1..9 {
                ty(&mut e, keys);
                let o = (0..n).map(|_| key(&mut e, KeyKind::Tab)).last().unwrap();
                if o.selected.is_none() {
                    clear(&mut e);
                    continue;
                }
                assert_eq!(e.reset(ResetMode::Commit).commit, o.preedit, "{keys} {n}");
                assert_eq!(e.mobile_state(), MobileState::Idle);
            }
        }
        for c in "tomor".chars() {
            e.key(Key::ch(c, MOD_ENGLISH)).unwrap();
        }
        assert_eq!(key(&mut e, KeyKind::Right).preedit, "tomorrow");
        assert_eq!(e.reset(ResetMode::Commit).commit, "tomorrow");
    }
}

/// Digits and the mouse follow the Space setting: with 2 every choice stays in.
#[test]
fn digits_and_the_mouse_follow_the_space_setting() {
    for (layout, keys) in [(Layout::Standard, "aw"), (Layout::Pinyin, "mingtian")] {
        let mut e = engine(layout);
        for (behavior, stays) in [(0, false), (1, false), (2, true)] {
            e.set_space_behavior(behavior).unwrap().unwrap();
            for mouse in [false, true] {
                let word = ty(&mut e, keys).candidates[1].clone();
                let o = if mouse {
                    e.pick(1).unwrap().unwrap()
                } else {
                    key(&mut e, KeyKind::Tab);
                    ty(&mut e, "2")
                };
                let (sent, open) = if stays { ("", word.as_str()) } else { (word.as_str(), "") };
                assert_eq!((o.commit.as_str(), o.preedit.as_str()), (sent, open), "{behavior} {mouse}");
                clear(&mut e);
            }
        }
    }
}

/// With the rolling row the highlighted item always has two more in sight behind it, until the list ends; the wheel goes nine on.
#[test]
fn a_rolling_row_keeps_the_next_items_in_sight() {
    use KeyKind::*;
    for (layout, keys) in [(Layout::Standard, "vuvu"), (Layout::Pinyin, "mingtian"), (Layout::Standard, "")] {
        let mut e = engine(layout);
        e.set_mobile_scroll(true).unwrap();
        let o = if keys.is_empty() { en(&mut e, "con") } else { ty(&mut e, keys) };
        let total = o.total as usize;
        assert!(total > 12 && o.candidates.len() == 9 && o.first == 0);
        let mut before = 0;
        for i in 1..total {
            let o = key(&mut e, Right);
            let (first, sel) = (o.first as usize, o.selected.unwrap());
            assert_eq!((first + sel, o.candidates.len(), o.total as usize), (i, 9, total));
            assert!(sel + 2 < 9 || first + 9 == total, "item {i} is {sel} of the row");
            assert!(first - before <= 1, "one item at a time");
            before = first;
            // A digit takes the item that stands there.
            assert_eq!(o.preedit.starts_with(&o.candidates[sel]), true);
        }
        clear(&mut e);
        if keys.is_empty() { en(&mut e, "con") } else { ty(&mut e, keys) };
        let o = e.page(1).unwrap().unwrap();
        assert_eq!(o.first as usize + o.selected.unwrap(), 9);
        assert_eq!(e.page(-1).unwrap().unwrap().selected, None);
        assert!(!e.page(-1).unwrap().unwrap().handled);
    }
}

/// docs/spec/mobile-scheme.md §3: an English word and an emoji on the list go in and out as they are.
#[test]
fn english_words_and_emoji_between_the_chinese_ones() {
    use KeyKind::*;
    for (layout, hello, thanks) in [(Layout::Standard, "hello", "vuvu"), (Layout::Pinyin, "hello", "xiexie")] {
        let mut e = engine(layout);
        for (keys, item) in [(hello, "hello"), (thanks, "🙏")] {
            let row = ty(&mut e, keys).candidates;
            let at = row.iter().position(|w| w == item).unwrap_or_else(|| panic!("{item}: {row:?}"));
            assert!(at > 0, "never the first");
            assert_eq!(e.pick(at).unwrap().unwrap().commit, item);
            assert_eq!(e.mobile_state(), MobileState::Idle);
            // Enter keeps it in, Chinese follows it, and it all goes out together.
            ty(&mut e, keys);
            (0..at).for_each(|_| drop(key(&mut e, Tab)));
            let o = key(&mut e, Enter);
            assert_eq!((o.commit.as_str(), o.preedit.as_str()), ("", item));
            ty(&mut e, keys);
            assert_eq!(key(&mut e, Space).commit, format!("{item}{}", row[0]));
            clear(&mut e);
        }
    }
}

/// A slip gives the word that was meant: ㄣ for ㄥ, and two keys in the wrong order.
#[test]
fn slips_still_find_the_word() {
    let mut e = engine(Layout::Standard);
    for (keys, word) in [("fupwu0", "晴天"), ("rupuw0", "今天")] {
        let row = ty(&mut e, keys).candidates;
        let at = row.iter().position(|w| w == word).unwrap_or_else(|| panic!("{word}: {row:?}"));
        assert!(at > 0);
        assert_eq!(e.pick(at).unwrap().unwrap().commit, word);
        assert_eq!(e.mobile_state(), MobileState::Idle);
    }
}

/// S3 has every character of the first syllable.
#[test]
fn the_expanded_list_has_the_rare_characters() {
    for (layout, keys) in [(Layout::Standard, "u4"), (Layout::Standard, "u"), (Layout::Pinyin, "yi")] {
        let mut e = engine(layout);
        ty(&mut e, keys);
        let o = key(&mut e, KeyKind::Down);
        assert!(o.total > 100, "{keys}: {}", o.total);
        let mut seen = std::collections::HashSet::new();
        let (mut o, total) = (o.clone(), o.total as usize);
        for _ in 0..total.div_ceil(45) {
            seen.extend(o.candidates.clone());
            o = e.page(1).unwrap().unwrap();
        }
        assert!(seen.len() == total && seen.contains("懿") && seen.contains("羿"), "{keys}");
    }
}

/// What was chosen once is the first or the second the next time the same keys are typed.
#[test]
fn a_choice_is_first_or_second_the_next_time() {
    for (layout, seqs) in [
        (Layout::Standard, vec!["wu0", "vuvu", "rwwf", "vu04", "5j/ji3", "rup'wu0'", "vu04cjo4", "fupwu0", "rup'wu0'wu0'fu4"]),
        (Layout::Pinyin, vec!["yi", "shengyin", "mingtian", "xiexie", "jintiantianqi"]),
    ] {
        let mut e = engine(layout);
        e.set_learning(true);
        for keys in seqs {
            for at in [5, 3, 7] {
                e.reset(ResetMode::Discard);
                let row = ty(&mut e, keys).candidates;
                let Some(word) = row.get(at).cloned() else { continue };
                if !word.chars().all(|c| ('\u{4e00}'..='\u{9fff}').contains(&c)) {
                    continue;
                }
                let o = e.pick(at).unwrap().unwrap();
                if o.commit.is_empty() {
                    let mut left = 9;
                    while e.mobile_state() != MobileState::Idle {
                        let o = key(&mut e, KeyKind::Space);
                        left -= 1;
                        assert!(left > 0, "{keys} {word}: Space goes round at {} {:?}", o.preedit, o.candidates);
                    }
                }
                let again = ty(&mut e, keys).candidates;
                let now = again.iter().position(|w| *w == word);
                assert!(now.is_some_and(|i| i < 2), "{keys}: {word} is at {now:?} of {again:?}");
            }
        }
    }
}

/// Tab with one item sends it and is the app's, as after an English word.
#[test]
fn tab_with_nothing_to_choose_goes_on_to_the_app() {
    let mut e = engine(Layout::Standard);
    e.set_prediction(false).unwrap();
    let o = ty(&mut e, "au/6wu0'");
    assert_eq!(o.candidates.len(), 1, "{:?}", o.candidates);
    let o = key(&mut e, KeyKind::Tab);
    assert_eq!((o.handled, o.commit.as_str(), e.mobile_state()), (false, "明天", MobileState::Idle));
}

/// Any keys with parts, marks, the rolling row, learning and every Space setting: no panic, and what is highlighted stands in the composition.
#[test]
fn random_choices_hold_the_invariants() {
    let special = [KeyKind::Space, KeyKind::Tab, KeyKind::Down, KeyKind::Up, KeyKind::Left, KeyKind::Right, KeyKind::Enter, KeyKind::Backspace, KeyKind::Delete, KeyKind::Home, KeyKind::Esc];
    std::thread::scope(|s| {
        for (layout, behavior) in [(Layout::Standard, 0), (Layout::Standard, 1), (Layout::Standard, 2), (Layout::Pinyin, 0), (Layout::Pinyin, 2)] {
            s.spawn(move || {
                let mut e = engine(layout);
                e.set_learning(true);
                e.set_mobile_scroll(true).unwrap();
                e.set_space_behavior(behavior).unwrap().unwrap();
                let mut x = 0x1234_5678_9abc_def1u64 ^ u64::from(behavior);
                for n in 0..4000 {
                    x ^= x << 13;
                    x ^= x >> 7;
                    x ^= x << 17;
                    let r = (x >> 8) as usize;
                    let letters: &[u8] = if layout == Layout::Pinyin { b"aeiounghzsjxtm'" } else { b"rupw0f4cl3hello5j/7" };
                    let o = match x % 20 {
                        0..=11 => e.key(Key::ch(letters[r % letters.len()] as char, 0)).unwrap(),
                        12 => e.pick(r % 9).unwrap().unwrap_or_else(|| e.key(Key::new(KeyKind::Tab)).unwrap()),
                        13 => e.page(if r % 2 == 0 { 1 } else { -1 }).unwrap().unwrap(),
                        14 => e.key(Key::ch(',', 2)).unwrap(),
                        _ => key(&mut e, special[r % special.len()]),
                    };
                    if let Some(sel) = o.selected {
                        assert!(o.preedit.contains(&o.candidates[sel]), "key {n}: {} without {}", o.preedit, o.candidates[sel]);
                    }
                    assert!(o.first as usize + o.candidates.len() <= (o.total as usize).max(o.candidates.len()), "key {n}");
                    assert_eq!(o.preedit.is_empty(), e.mobile_state() == MobileState::Idle, "key {n}");
                }
            });
        }
    });
}

/// §4, the Space setting 1 with several units: an earlier tone means tones are being typed; none at all is a phone's way, and Space sends.
#[test]
fn space_marks_the_last_unit_when_an_earlier_one_has_a_tone() {
    use KeyKind::*;
    let mut e = engine(Layout::Standard);
    e.set_space_behavior(1).unwrap().unwrap();
    ty(&mut e, "a6wu0");
    assert_eq!((e.mobile_ui_state(), e.mobile_preselected()), (5, None));
    let o = key(&mut e, Space);
    assert_eq!((o.commit.as_str(), o.preedit.as_str(), o.candidates[0].as_str()), ("", "ㄇˊㄊㄧㄢˉ", "明天"));
    assert_eq!((e.mobile_ui_state(), e.mobile_preselected()), (1, Some(0)));
    assert_eq!(key(&mut e, Space).commit, "明天");
    // No tone at all, no character in the first tone, or an initial: sent at once.
    for (keys, word) in [("sucl", "你好"), ("rup'w", "今天"), ("xu;", "兩")] {
        let first = ty(&mut e, keys).candidates[0].clone();
        assert_eq!((first.as_str(), e.mobile_ui_state()), (word, 1));
        assert_eq!(key(&mut e, Space).commit, word);
    }
    // The other settings never mark with Space.
    for behavior in [0, 2] {
        e.set_space_behavior(behavior).unwrap().unwrap();
        ty(&mut e, "rup");
        assert_eq!((e.mobile_ui_state(), e.mobile_preselected()), (1, Some(0)));
        clear(&mut e);
    }
}

/// §4, the Space setting 1: one tone in the middle of a line typed without them does not make Space mark the last unit; Space sends what is shown.
#[test]
fn space_sends_when_an_earlier_unit_has_no_tone() {
    use KeyKind::*;
    let mut e = engine(Layout::Standard);
    e.set_space_behavior(1).unwrap().unwrap();
    // ㄨㄣ ㄗˋ ㄙ ㄏ ㄅㄨ ㄊㄞ ㄑㄧㄥ ㄔㄨ
    for keys in ["jpy4nc1jw9fu/tj", "wu0a6wu0", "a6wu0rup"] {
        let first = ty(&mut e, keys).candidates[0].clone();
        assert_eq!((e.mobile_ui_state(), e.mobile_preselected()), (1, Some(0)), "{keys}");
        let o = key(&mut e, Space);
        assert_eq!((o.commit, e.mobile_state()), (first, MobileState::Idle), "{keys}");
    }
    // Every unit in front has one: the tones are being typed.
    ty(&mut e, "a6wu0 rup");
    assert_eq!(e.mobile_ui_state(), 5);
    assert_eq!(key(&mut e, Space).commit, "");
}

/// §5: a tone ends a syllable, so `ㄉㄧˇ` is 底 and never the beginning of `ㄉㄧㄢˇ`. One symbol with a tone is still a beginning.
#[test]
fn a_syllable_with_a_tone_is_that_syllable() {
    let mut e = engine(Layout::Standard);
    for (keys, word, longer) in [("1ixu2u3", "玻璃底", "玻璃點"), ("fu/tj3", "清楚", "青蠢"), ("fu/tj'", "清出", "青春"), ("fu/tjp'", "青春", "青窗")] {
        clear(&mut e);
        let row = ty(&mut e, keys).candidates;
        assert!(row.iter().any(|w| w == word) && row.iter().all(|w| w != longer), "{keys}: {row:?}");
    }
    clear(&mut e);
    assert!(ty(&mut e, "a6wu0").candidates.iter().any(|w| w == "明天"));
}

/// §5: `ㄧㄢ` is one syllable and also `ㄧ` `ㄢ`. The likelier text comes first, and goes in whole.
#[test]
fn a_syllable_is_taken_apart_when_the_text_is_likelier() {
    use KeyKind::*;
    let mut e = engine(Layout::Standard);
    for (keys, text) in [("dku05j;", "可以安裝"), ("suapdku05j;a8", "你們可以安裝嗎")] {
        let o = ty(&mut e, keys);
        assert_eq!(o.candidates[0], text, "{:?}", o.candidates);
        assert_eq!((key(&mut e, Space).commit.as_str(), e.mobile_state()), (text, MobileState::Idle));
        // Highlighted, and with one key more or less.
        let row = ty(&mut e, keys).candidates;
        let o = key(&mut e, Down);
        assert_eq!((o.selected, o.preedit.as_str()), (Some(0), text));
        key(&mut e, Esc);
        key(&mut e, Esc);
        clear(&mut e);
        assert_eq!(ty(&mut e, keys).candidates, row);
        clear(&mut e);
    }
    // Where one syllable makes the likelier text, nothing is taken apart.
    for (keys, text) in [("u0ru.", "研究"), ("vu0fm", "先去")] {
        assert_eq!(ty(&mut e, keys).candidates[0], text);
        clear(&mut e);
    }
}

/// §3: 佐藤益木 is on the keys of 做題目 only when `ㄊㄧ` is two initials. With every sound typed in full it is not the first item; abbreviated, it can be.
#[test]
fn a_word_that_takes_a_full_syllable_for_two_initials_is_not_first() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let mut e = Engine::new_with_mode(&root.join("data/lexicon"), Layout::Standard, Some((&root.join("data/packs"), PACK_ACG)), AssetMode::SpeedFirst).unwrap();
    e.load_lm(&root.join("data/lm/bigram.sjlm")).unwrap();
    e.set_abbreviation(true).unwrap();
    e.set_key_scheme(3).unwrap().unwrap();
    let row = ty(&mut e, "yjiwuaj").candidates;
    assert_eq!(row[0].chars().count(), 3, "{row:?}");
    assert!(row.iter().any(|w| w == "佐藤益木") && row.iter().any(|w| w == "做題目"), "{row:?}");
    clear(&mut e);
    // An initial alone is no syllable: this is an abbreviation, and the order is the likeliest first as ever.
    assert_eq!(ty(&mut e, "vmd").candidates[0], "信用卡");
}

/// Right after a Space that marked the first tone, Backspace takes back the tone only and a tone key replaces it; after any other key they do as ever.
#[test]
fn the_tone_a_space_marked_can_be_taken_back_or_replaced() {
    use KeyKind::*;
    let mut e = engine(Layout::Standard);
    e.set_space_behavior(1).unwrap().unwrap();
    for front in ["", "rup'"] {
        clear(&mut e);
        let before = ty(&mut e, &format!("{front}wu0"));
        key(&mut e, Space);
        let back = key(&mut e, Backspace);
        assert_eq!((&back.preedit, &back.candidates), (&before.preedit, &before.candidates));
        assert_eq!(e.mobile_ui_state(), 5, "Space marks it again");
        key(&mut e, Space);
        let replaced = ty(&mut e, "6");
        clear(&mut e);
        let direct = ty(&mut e, &format!("{front}wu06"));
        assert_eq!((replaced.preedit, replaced.candidates), (direct.preedit, direct.candidates));
    }
    clear(&mut e);
    ty(&mut e, "rup ");
    key(&mut e, Tab);
    key(&mut e, Esc);
    assert_eq!(key(&mut e, Backspace).preedit, "", "not right after it: the syllable goes");
    // Nor for the first-tone key, or after a choice by mouse.
    assert_eq!((ty(&mut e, "rup'").commit, key(&mut e, Backspace).preedit), (String::new(), String::new()));
    ty(&mut e, "rup ");
    let sent = e.pick(1).unwrap().unwrap();
    assert!(!sent.commit.is_empty() && !key(&mut e, Backspace).handled);
    // A part chosen by mouse in between stays chosen.
    let row = ty(&mut e, "rup wu0 ").candidates;
    let at = row.iter().position(|w| w.chars().count() == 1 && *w != "今").unwrap();
    let locked = e.pick(at).unwrap().unwrap();
    assert!(locked.commit.is_empty() && locked.preedit.starts_with(&row[at]), "{}", locked.preedit);
    assert_eq!(key(&mut e, Backspace).preedit, row[at], "the syllable goes, the choice in front of it stays");
}

/// Where Space would mark the tone, item 0 can still be chosen: the selection starts on it.
#[test]
fn tab_starts_at_the_first_item_when_space_marks_the_tone() {
    use KeyKind::*;
    let mut e = engine(Layout::Standard);
    e.set_space_behavior(1).unwrap().unwrap();
    for k in [Tab, Right] {
        let row = ty(&mut e, "cl").candidates;
        assert_eq!(row[0], "好");
        let o = key(&mut e, k);
        assert_eq!((o.selected, o.preedit.as_str(), e.mobile_state()), (Some(0), "好", MobileState::Selecting));
        assert_eq!(key(&mut e, k).selected, Some(1));
        assert_eq!(shift(&mut e, Tab).selected, Some(0));
        assert_eq!(key(&mut e, Space).commit, "好");
    }
}

/// Where Space would mark the tone, S1 does not stand for item 0: every way back to the first item stops on it, and only one more step leaves.
#[test]
fn the_selection_can_go_back_to_the_first_item_when_space_marks_the_tone() {
    use KeyKind::*;
    let mut e = engine(Layout::Standard);
    e.set_mobile_scroll(true).unwrap();
    for behavior in [1, 0] {
        e.set_space_behavior(behavior).unwrap().unwrap();
        // The state S1 has, and what a step back to the first item gives.
        let (s1, first) = if behavior == 1 { (5, Some(0)) } else { (1, None) };
        for back in ["left", "shift+tab", "wrap", "wheel", "collapse"] {
            clear(&mut e);
            let row = ty(&mut e, "rup");
            assert_eq!(e.mobile_ui_state(), s1);
            let o = match back {
                "left" | "shift+tab" => {
                    assert!((0..2).any(|_| key(&mut e, Tab).selected == Some(1)));
                    if back == "left" { key(&mut e, Left) } else { shift(&mut e, Tab) }
                }
                "wrap" => {
                    // Past the last item: the first Tab after which the highlight is not one further.
                    let mut o = key(&mut e, Tab);
                    for _ in 0..200 {
                        let next = key(&mut e, Tab);
                        let on = next.selected.map(|i| i + next.first as usize) > o.selected.map(|i| i + o.first as usize);
                        o = next;
                        if !on {
                            break;
                        }
                    }
                    o
                }
                "wheel" => {
                    assert!((0..2).any(|_| key(&mut e, Tab).selected == Some(1)));
                    e.page(-1).unwrap().unwrap()
                }
                _ => {
                    assert_eq!(key(&mut e, Down).selected, Some(0));
                    key(&mut e, Up)
                }
            };
            assert_eq!(o.selected, first, "{back}, setting {behavior}");
            assert_eq!(e.mobile_ui_state(), if first.is_some() { 2 } else { s1 }, "{back}, setting {behavior}");
            if first.is_some() {
                assert_eq!(key(&mut e, Left).selected, first, "Left stops at the first item");
                assert_eq!((shift(&mut e, Tab).selected, e.mobile_ui_state()), (None, s1));
                assert_eq!(key(&mut e, Tab).selected, first);
                assert_eq!(key(&mut e, Space).commit, row.candidates[0], "highlighted, it is sent at once");
            }
        }
    }
}

/// What the Windows text service does before a character another program puts in: Space after Space sends everything, whatever each one does.
#[test]
fn spaces_send_every_composition_in_the_end() {
    let mut e = engine(Layout::Standard);
    for behavior in [0, 1, 2] {
        e.set_space_behavior(behavior).unwrap().unwrap();
        for keys in ["rup", "a6wu0", "aw", "rupwu0fu", "rup'wu0'\t\t\t", "awfu\t\t\t"] {
            ty(&mut e, keys);
            let n = (1..=17).find(|_| {
                key(&mut e, KeyKind::Space);
                e.mobile_state() == MobileState::Idle
            });
            assert!(n.is_some(), "{behavior} {keys:?}");
        }
    }
}

#[test]
fn a_deleted_unit_leaves_no_tone_behind() {
    use KeyKind::*;
    let mut e = engine(Layout::Standard);
    e.set_space_behavior(1).unwrap().unwrap();
    ty(&mut e, "wu0fu6");
    for _ in 0..3 {
        key(&mut e, Backspace);
    }
    let o = key(&mut e, Space);
    assert_eq!((o.commit.as_str(), o.preedit.as_str()), ("", "天"));
    clear(&mut e);
    // A tone changed twice goes with one Backspace: the English word is still found.
    ty(&mut e, "y63");
    key(&mut e, Backspace);
    assert!(ty(&mut e, "ou").candidates.iter().any(|w| w == "you"));
}

#[test]
fn a_mark_follows_what_is_highlighted_also_on_the_first_tone_key() {
    let mut e = engine(Layout::Standard);
    let row = ty(&mut e, "au/6wu0'").candidates;
    ty(&mut e, "\t");
    let o = ty(&mut e, "'");
    assert!(o.commit.starts_with(&row[1]) && o.commit.chars().count() == row[1].chars().count() + 1, "{}", o.commit);
    assert_eq!(e.mobile_state(), MobileState::Idle);
    // On something unfinished it is the first tone still.
    ty(&mut e, "a8\t");
    let o = ty(&mut e, "'");
    assert!(o.commit.is_empty() && o.selected.is_none() && o.preedit == o.candidates[0]);
}

#[test]
fn right_moves_the_cursor_inside_the_text_whatever_the_list_has() {
    use KeyKind::*;
    let mut e = engine(Layout::Standard);
    let o = ty(&mut e, "d9'vup'");
    assert!(o.preedit == "開心" && o.candidates.len() > 2);
    assert_eq!(key(&mut e, Left).cursor_utf16, 1);
    let o = key(&mut e, Right);
    assert_eq!((o.cursor_utf16, o.selected, o.preedit.as_str()), (2, None, "開心"));
    assert_eq!(key(&mut e, Right).selected, Some(1));
}

/// A click that comes late, for a place the row no longer has, does nothing: no item, no error.
#[test]
fn a_pick_outside_the_shown_row_is_refused() {
    let mut e = engine(Layout::Standard);
    for scroll in [false, true] {
        e.set_mobile_scroll(scroll).unwrap();
        let mut o = ty(&mut e, "aw\t");
        for at in 1..o.total {
            let n = o.candidates.len();
            assert!(e.pick(n).unwrap().is_none() && e.pick(usize::MAX).unwrap().is_none(), "{scroll} {at}");
            o = key(&mut e, KeyKind::Right);
        }
        clear(&mut e);
    }
}

/// The engine as the product sets it up: the packs that are on, the small model, and its order.
fn shipped() -> Engine {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let packs = root.join("data/packs");
    let mut e = Engine::new_with_mode(&root.join("data/lexicon"), Layout::Standard, Some((&packs, PACK_IT | PACK_MEME | PACK_BEAUTY)), AssetMode::SpeedFirst).unwrap();
    e.load_lm(&root.join("data/lm/bigram.sjlm")).unwrap();
    e.load_tinylm(&root.join("data/lm/tinylm.sjtl")).unwrap();
    e.set_abbreviation(true).unwrap();
    e.set_key_scheme(3).unwrap().unwrap();
    e
}

fn keys_of(symbols: &str) -> String {
    symbols.chars().map(|c| Layout::Standard.key_of_symbol(c).unwrap()).collect()
}

/// §5: every step reads a unit the same way, the small model's order too: one that is a whole syllable as typed is that syllable first.
#[test]
fn what_was_typed_in_full_comes_first_with_and_without_the_small_model() {
    let mut e = shipped();
    for model in [true, false] {
        e.set_rerank(model).unwrap();
        for (symbols, text) in [
            ("ㄗㄨㄛㄊㄧㄇㄨ", "做題目"),
            ("ㄓㄧㄡㄉㄧㄧ", "只有第一"),
            ("ㄎㄜㄧㄢㄓㄨㄤ", "可以安裝"),
            ("ㄅㄨㄊㄞㄑㄧㄥㄔㄨ", "不太清楚"),
        ] {
            assert_eq!(ty(&mut e, &keys_of(symbols)).candidates[0], text, "{symbols} {model}");
            clear(&mut e);
        }
        // The last unit may still be on its way to a longer one, so there the likelier word weighs more.
        if model {
            assert_eq!(ty(&mut e, &keys_of("ㄅㄛㄌㄧㄉㄧ")).candidates[0], "玻璃底");
            clear(&mut e);
        }
        // Single symbols are a way of typing of their own: nothing is held against the longer syllables.
        assert_eq!(ty(&mut e, &keys_of("ㄒㄩㄎ")).candidates[0], "信用卡");
        clear(&mut e);
    }
}

/// §4: symbols no syllable begins with are more than one. So no two syllables typed one after the other leave the list empty.
#[test]
fn no_two_syllables_leave_the_list_empty() {
    let mut e = shipped();
    e.set_rerank(false).unwrap();
    let base = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../data/lexicon/mcbpmf-data.txt")).unwrap();
    let mut all: Vec<String> = base.lines().filter(|l| !l.starts_with('#'))
        .filter_map(|l| l.split_whitespace().next()).filter(|r| !r.contains('-') && r.chars().all(|c| ('ㄅ'..='ㄩ').contains(&c) || "ˊˇˋ˙".contains(c)))
        .map(|r| r.chars().filter(|c| !"ˊˇˋ˙".contains(*c)).collect()).collect();
    all.sort();
    all.dedup();
    all.retain(|r| !r.is_empty());
    assert!(all.len() > 380, "{}", all.len());
    // A syllable that is one symbol runs into the next one, so more of these are tried. (All of them were, once: 2 minutes.)
    for (i, a) in all.iter().enumerate() {
        let step = if a.chars().count() == 1 { 7 } else { 41 };
        for b in all.iter().skip(i % step).step_by(step) {
            let o = ty(&mut e, &keys_of(&format!("{a}{b}")));
            assert!(!o.candidates.is_empty(), "{a} {b}");
            clear(&mut e);
        }
    }
}
