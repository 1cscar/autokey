//! Hit rates of key scheme 3 (docs/spec/mobile-scheme.md §7) on the words of `shanjie-eval --abbr A|C --abbr-engine-dump`:
//!   cargo run --release -p core --example mobile_eval -- <dump.tsv> [more]
//! With `--time` first: the time of each key of the same units typed on without a break, ten at a time, by how many units are unfinished.
//! The data is mapped whole, as the Windows host has it. `--data <folder>` and then `--no-model` in front reads another folder of `lexicon`, `packs` and `lm`, for the
//! times of the prebuilt files.
//! Reads columns 2 (the word in front), 4 (the units) and 5 (the answer); types the units after that word and looks the answer up in the list.
use core::engine::*;
use std::path::Path;

fn main() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let data = if args.first().is_some_and(|a| a == "--data") { args.drain(..2).nth(1).unwrap().into() } else { root.join("data") };
    let packs = data.join("packs");
    let mut e = Engine::new_with_mode(&data.join("lexicon"), Layout::Standard, Some((&packs, PACK_ACG | PACK_IT | PACK_MEME | PACK_BEAUTY)), AssetMode::SpeedFirst).unwrap();
    e.load_lm(&data.join("lm/bigram.sjlm")).unwrap();
    e.load_tinylm(&data.join("lm/tinylm.sjtl")).unwrap();
    // `--no-model`: without the small model's order (docs/spec/mobile-scheme.md §5).
    let model = args.first().is_none_or(|a| a != "--no-model");
    if !model {
        args.remove(0);
    }
    e.set_rerank(model).unwrap();
    e.set_rerank_pool(core::tinylm::rowpool::get_or_build());
    e.set_learning(false);
    e.set_abbreviation(true).unwrap();
    e.set_key_scheme(3).unwrap().unwrap();
    if args.first().is_some_and(|a| a == "--time") {
        args.remove(0);
        return time(&mut e, &args);
    }
    for file in args {
        // By word length: all, then 1, 2, 3 to 4 characters; words, first, top 3, top 9, anywhere in the list.
        let mut n = [[0usize; 5]; 4];
        for l in std::fs::read_to_string(&file).unwrap().lines() {
            let f: Vec<&str> = l.split('\t').collect();
            e.reset(ResetMode::Discard);
            e.set_left_context(if f[1] == "<s>" { "" } else { f[1] });
            for u in f[3].split(' ') {
                for c in u.split('/').next().unwrap().chars() {
                    e.key(Key::ch(Layout::Standard.key_of_symbol(c).unwrap(), 0)).unwrap();
                }
            }
            let mut rank = None;
            let o = e.key(Key::new(KeyKind::Down)).unwrap();
            if let Some(i) = o.candidates.iter().position(|w| w == f[4]) {
                rank = Some(i);
            }
            let len = f[4].chars().count();
            for g in [Some(0), match len { 1 => Some(1), 2 => Some(2), 3 | 4 => Some(3), _ => None }].into_iter().flatten() {
                n[g][0] += 1;
                for (k, top) in [1, 3, 9, 45].into_iter().enumerate() {
                    n[g][k + 1] += usize::from(rank.is_some_and(|r| r < top));
                }
            }
        }
        for (name, r) in ["all", "len1", "len2", "len3-4"].iter().zip(n) {
            let pct = |x: usize| 100.0 * x as f64 / r[0].max(1) as f64;
            println!("{file}\t{name}\tn={}\ttop1={:.1}\ttop3={:.1}\ttop9={:.1}\ttop45={:.1}", r[0], pct(r[1]), pct(r[2]), pct(r[3]), pct(r[4]));
        }
    }
}

fn time(e: &mut Engine, files: &[String]) {
    for file in files {
        let text = std::fs::read_to_string(file).unwrap();
        let units: Vec<&str> = text.lines().flat_map(|l| l.split('\t').nth(3).unwrap().split(' ')).map(|u| u.split('/').next().unwrap()).collect();
        let mut t: Vec<Vec<f64>> = vec![Vec::new(); 11];
        let mut back = Vec::new();
        for (pass, seq) in units.chunks(10).take(1).chain(units.chunks(10)).enumerate() {
            e.reset(ResetMode::Discard);
            for c in seq.iter().flat_map(|u| u.chars()) {
                let k = Key::ch(Layout::Standard.key_of_symbol(c).unwrap(), 0);
                let at = std::time::Instant::now();
                e.key(k).unwrap();
                let ms = at.elapsed().as_secs_f64() * 1e3;
                if pass > 0 {
                    t[e.pending_units().len().min(10)].push(ms); // the first chunk only warms up
                }
            }
            let at = std::time::Instant::now();
            e.key(Key::new(KeyKind::Backspace)).unwrap();
            back.push(at.elapsed().as_secs_f64() * 1e3);
        }
        let show = |name: &str, v: &mut Vec<f64>| {
            v.sort_by(f64::total_cmp);
            if let Some(max) = v.last() {
                println!("{file}\t{name}\tkeys={}\tp50={:.2}\tp95={:.2}\tmax={:.2}", v.len(), v[v.len() / 2], v[v.len() * 95 / 100], max);
            }
        };
        let mut all: Vec<f64> = t.iter().flatten().copied().collect();
        show("all", &mut all);
        t.iter_mut().enumerate().for_each(|(i, v)| show(&format!("{i} units"), v));
        show("Backspace", &mut back);
    }
}
