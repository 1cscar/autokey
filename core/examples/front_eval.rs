//! Hit rates of key scheme 3 with the text in front as an app gives it (docs/spec/mobile-scheme.md §7), with and without the small model's order:
//!   cargo run --release -p core --example front_eval -- <rows> [more]
//! Rows are `text in front|text|reading`. Each row is cut into the longest words of the lexicon (1 to 4 characters), each typed after everything in
//! front of it; `phrase` is the first five characters of a row typed without a break. `A`: the first symbol of every character; `C`: all but the tones;
//! `S` and `T`: the same with the tone of the last of several characters.
use core::engine::*;
use std::path::Path;

fn main() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let packs = root.join("data/packs");
    let mask = PACK_ACG | PACK_IT | PACK_MEME | PACK_BEAUTY;
    let mut e = Engine::new_with_mode(&root.join("data/lexicon"), Layout::Standard, Some((&packs, mask)), AssetMode::SpeedFirst).unwrap();
    e.load_lm(&root.join("data/lm/bigram.sjlm")).unwrap();
    e.load_tinylm(&root.join("data/lm/tinylm.sjtl")).unwrap();
    e.set_rerank_pool(core::tinylm::rowpool::get_or_build());
    e.set_learning(false);
    e.set_abbreviation(true).unwrap();
    e.set_key_scheme(3).unwrap().unwrap();
    let (lex, _) = load_lexicon_packs(&root.join("data/lexicon"), Some((&packs, mask))).unwrap();
    // (group, text in front, the answer, its syllables)
    let mut asked: Vec<(usize, String, String, Vec<String>)> = Vec::new();
    for f in std::env::args().skip(1) {
        for l in std::fs::read_to_string(&f).unwrap().lines().filter(|l| !l.starts_with('#')) {
            let p: Vec<&str> = l.split('|').collect();
            let (Some(text), Some(syl)) = (p.get(1), p.get(2)) else { continue };
            let text: Vec<char> = text.chars().collect();
            let syl: Vec<String> = syl.split_whitespace().map(String::from).collect();
            if text.len() != syl.len() {
                continue;
            }
            let part = |a: usize, b: usize| text[a..b].iter().collect::<String>();
            if text.len() >= 5 {
                asked.push((5, p[0].to_string(), part(0, 5), syl[..5].to_vec()));
            }
            let mut i = 0;
            while i < text.len() {
                let word = (1..=4.min(text.len() - i)).rev().find(|&n| lex.entries(&syl[i..i + n]).iter().any(|(x, _)| **x == *part(i, i + n)));
                if let Some(n) = word {
                    asked.push((n, format!("{}{}", p[0], part(0, i)), part(i, i + n), syl[i..i + n].to_vec()));
                }
                i += word.unwrap_or(1);
            }
        }
    }
    for mode in ["A", "C", "T", "S"] {
        for model in [false, true] {
            e.set_rerank(model).unwrap();
            let mut n = [[0usize; 4]; 6];
            for (group, left, answer, syl) in &asked {
                e.reset(ResetMode::Discard);
                e.set_left_context(left);
                let mut row = Vec::new();
                for (i, s) in syl.iter().enumerate() {
                    for c in s.chars().filter(|c| Layout::Standard.key_of_symbol(*c).is_some()).take(if matches!(mode, "A" | "S") { 1 } else { 3 }) {
                        row = e.key(Key::ch(Layout::Standard.key_of_symbol(c).unwrap(), 0)).unwrap().candidates;
                    }
                    if matches!(mode, "T" | "S") && i + 1 == syl.len() && i > 0 {
                        let key = s.chars().find_map(|c| "ˊˇˋ˙".chars().position(|t| t == c)).map_or('\'', |t| ['6', '3', '4', '7'][t]);
                        row = e.key(Key::ch(key, 0)).unwrap().candidates;
                    }
                }
                let rank = row.iter().position(|w| w == answer);
                n[*group][0] += 1;
                for (k, top) in [1, 3, 9].into_iter().enumerate() {
                    n[*group][k + 1] += usize::from(rank.is_some_and(|r| r < top));
                }
            }
            for (g, name) in [(1, "1"), (2, "2"), (3, "3"), (4, "4"), (5, "phrase")] {
                let p = |k: usize| 100.0 * n[g][k] as f64 / n[g][0].max(1) as f64;
                println!("{mode}\tmodel={model}\t{name}\tn={}\ttop1={:.1}\ttop3={:.1}\ttop9={:.1}", n[g][0], p(1), p(2), p(3));
            }
        }
    }
}
