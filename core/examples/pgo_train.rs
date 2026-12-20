//! What a profile-guided build of the Windows host learns from (docs/spec/release-and-ci.md, scripts/windows/build-msi.ps1 `-Pgo`): the keys of key
//! scheme 3 on public text, in the proportions people type them. An instrumented build of this program writes the profile; its output means nothing.
//!   cargo run --release -p core --example pgo_train -- [<data folder>]
//! The folder holds `lexicon`, `packs` and `lm`, with the prebuilt files as installed; without it the repository's `data` is read.
use core::engine::*;
use std::path::Path;

fn main() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let data = std::env::args_os().nth(1).map_or_else(|| root.join("data"), Into::into);
    let text = std::fs::read_to_string(root.join("eval/dev/user-typing.txt")).unwrap();
    // `context|text|reading`, the syllables apart.
    let rows: Vec<(&str, Vec<&str>)> = text.lines().filter_map(|l| {
        let mut f = l.split('|');
        let (left, _, reading) = (f.next()?, f.next()?, f.next()?);
        Some((left, reading.split_whitespace().collect()))
    }).collect();
    let mut n = 0usize;
    for (pass, layout) in [Layout::Standard, Layout::Pinyin].into_iter().enumerate() {
        let packs = data.join("packs");
        let mut e = Engine::new_with_mode(&data.join("lexicon"), layout, Some((&packs, PACK_ACG | PACK_IT | PACK_MEME | PACK_BEAUTY)), AssetMode::SpeedFirst).unwrap();
        e.load_lm(&data.join("lm/bigram.sjlm")).unwrap();
        e.load_tinylm(&data.join("lm/tinylm.sjtl")).unwrap();
        e.set_rerank(true).unwrap();
        e.set_rerank_pool(core::tinylm::rowpool::get_or_build());
        assert!(data == root.join("data") || e.predidx_source() == "mmap", "the prebuilt files are not read");
        e.set_abbreviation(true).unwrap();
        e.set_key_scheme(3).unwrap().unwrap();
        let mut press = |e: &mut Engine, k: Key| n += e.key(k).unwrap().candidates.len();
        let special = |k: KeyKind| Key::new(k);
        if pass == 1 {
            for s in ["jintiantianqihenhao", "womenmingtianyiqichifan", "nihao", "xiexie", "mtjian", "zhegewentiwobuzhidao", "qingwenzhelishinali", "wxsm"] {
                for _ in 0..10 {
                    s.chars().for_each(|c| press(&mut e, Key::ch(c, 0)));
                    press(&mut e, special(KeyKind::Space));
                }
            }
            continue;
        }
        for (i, (left, syllables)) in rows.iter().enumerate() {
            e.reset(ResetMode::Discard);
            e.set_left_context(left);
            for word in syllables.chunks(2 + i % 3) {
                for s in word {
                    let full = i % 3 == 0;
                    let symbols = s.chars().filter(|c| layout.key_of_symbol(*c).is_some());
                    symbols.take(if full { 4 } else { 1 }).for_each(|c| press(&mut e, Key::ch(layout.key_of_symbol(c).unwrap(), 0)));
                    if full {
                        let tone = match s.chars().last() { Some('ˊ') => '6', Some('ˇ') => '3', Some('ˋ') => '4', Some('˙') => '7', _ => '\'' };
                        press(&mut e, Key::ch(tone, 0));
                    }
                }
                match i % 5 {
                    0 => press(&mut e, special(KeyKind::Tab)),
                    1 => press(&mut e, special(KeyKind::Backspace)),
                    2 => press(&mut e, special(KeyKind::Down)),
                    _ => {}
                }
                press(&mut e, special(KeyKind::Space));
            }
        }
        for w in "thank you for the message I will be there tomorrow morning please let me know if anything changes".split(' ') {
            w.chars().for_each(|c| press(&mut e, Key::ch(c.to_ascii_lowercase(), MOD_ENGLISH)));
            press(&mut e, special(KeyKind::Space));
        }
    }
    println!("{n}");
}
