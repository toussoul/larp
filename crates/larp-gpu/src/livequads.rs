//! `LARP_NO_LIVE_QUADS`: pixel programs translated with their killed pixels leaving at the
//! kill, not going on with their 2x2 quad.
//!
//! A pixel program whose killed lanes go on with their quad
//! (`larp_shader::structure::live_quad_sources`) asks the quad's four lanes at each kill.
//! On AMD cards programs of that form removed the device seconds to minutes into the world
//! with a page fault (gamingwithhomie/larp #353 and #430, iceboerg00/larp-amd #119). larp-amd
//! (5d8a17b, 1b44bb3) translates the programs device-removed reports name in the other form
//! (`larp_shader::structure::without_live_quads`), by default on an AMD host.
//!
//! This is that choice made here instead of in the translator: the translation cache's key
//! holds the translator's whole source (`crate::shader_cache`), so a change there has every
//! shader translated again at the next start. The programs taken are translated at each
//! start instead, outside the cache (three by default). Their host pipelines are named by
//! the translated code (`crate::pipeline::blobs`), so only those are compiled again.
//!
//! Not set: [`DEFAULT`] on an AMD host, none on another. `0`, `off`, `none`: none. `1`, `on`,
//! `all`: every pixel program (each translated at every start: slow). Else a list of program
//! hashes (16 hex digits each, by commas).

use std::sync::OnceLock;

use larp_shader::emit::HostShader;

/// The programs device-removed reports name (two from larp's issue 353, one from larp-amd's
/// issue 119; 35dff73759428365 learned on RX 9000 in larp-amd issues 476 and 479,
/// b37565055f2f7d3b on RX 7000 in issues 493 and 526: larp-amd a36fdaf, are **not** in the list
/// here: on an RX 9070 XT under RADV that form of them left parts of the picture black, 2026-12-08;
/// `larp_shader::emit::heap_first_lane` is what stands for them).
const DEFAULT: [&str; 3] = ["43fc2af1f70920f1", "59b1ba494f18c894", "c10e7d95d8266d2a"];

#[derive(Debug, Clone, PartialEq, Eq)]
enum Asked {
    ByHost,
    None,
    All,
    Named(Vec<String>),
}

fn parse(value: Option<&str>) -> Asked {
    let v = value.map(str::trim).unwrap_or_default().to_ascii_lowercase();
    match v.as_str() {
        "" => Asked::ByHost,
        "0" | "off" | "none" => Asked::None,
        "1" | "on" | "all" => Asked::All,
        list => {
            let hash = |h: &str| (h.len() == 16 && h.bytes().all(|b| b.is_ascii_hexdigit())).then(|| h.to_owned());
            let named: Option<Vec<String>> = list.split(',').map(str::trim).filter(|h| !h.is_empty()).map(hash).collect();
            match named {
                Some(named) if !named.is_empty() => Asked::Named(named),
                // One name that is no hash: as not set, so an AMD host keeps its default.
                _ => Asked::ByHost,
            }
        }
    }
}

impl Asked {
    fn takes(&self, host_amd: bool, hash: &str) -> bool {
        match self {
            Asked::ByHost => host_amd && DEFAULT.contains(&hash),
            Asked::None => false,
            Asked::All => true,
            Asked::Named(named) => named.iter().any(|n| n == hash),
        }
    }
}

fn asked() -> &'static Asked {
    static ASKED: OnceLock<Asked> = OnceLock::new();
    ASKED.get_or_init(|| parse(std::env::var("LARP_NO_LIVE_QUADS").ok().as_deref()))
}

/// Whether the pixel program `hash` is translated with its killed pixels leaving at the kill.
pub(crate) fn takes(stage: &str, hash: &str) -> bool {
    if stage != "pixel" || *asked() == Asked::None {
        return false;
    }
    let amd = crate::host::host().is_some_and(|h| h.is_amd());
    let takes = asked().takes(amd, &hash.to_ascii_lowercase());
    if takes {
        static SAID: std::sync::Once = std::sync::Once::new();
        SAID.call_once(|| {
            tracing::info!(
                asked = ?asked(),
                default = ?DEFAULT,
                "shader translation: killed pixels leave at the kill, not with their quad, in the pixel programs \
                 LARP_NO_LIVE_QUADS takes (0 turns it off)"
            );
        });
    }
    takes
}

/// The translation of a program [`takes`] takes, or with `quad_masked` its quad mask
/// variant: made now, not read from the translation cache nor written to it.
pub(crate) fn host_shader(container: &[u8], quad_masked: bool) -> Result<HostShader, String> {
    larp_shader::structure::without_live_quads(|| {
        if quad_masked {
            larp_shader::emit::translate_quad_masked(container)
        } else {
            larp_shader::emit::translate(container)
        }
    })
    .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::{Asked, DEFAULT, parse};

    #[test]
    fn unset_takes_the_default_list_on_an_amd_host_and_none_on_another() {
        for unset in [None, Some(""), Some("  ")] {
            let asked = parse(unset);
            assert_eq!(asked, Asked::ByHost);
            for program in DEFAULT {
                assert!(asked.takes(true, program));
                assert!(!asked.takes(false, program));
            }
            assert!(!asked.takes(true, "0000000000000001"));
        }
    }

    #[test]
    fn off_all_and_lists_are_read() {
        for off in ["0", "off", " None "] {
            assert!(!parse(Some(off)).takes(true, DEFAULT[0]));
        }
        for all in ["1", "on", "ALL"] {
            assert!(parse(Some(all)).takes(false, "0000000000000001"));
        }
        let named = parse(Some(" C10E7D95D8266D2A , 43fc2af1f70920f1,"));
        assert!(named.takes(false, "c10e7d95d8266d2a"));
        assert!(named.takes(false, "43fc2af1f70920f1"));
        assert!(!named.takes(true, "59b1ba494f18c894"));
        // A name that is no hash: as not set.
        for bad in ["yes please", "c10e7d95d8266d2", "c10e7d95d8266d2a,zz"] {
            assert_eq!(parse(Some(bad)), Asked::ByHost, "{bad:?}");
        }
    }
}
