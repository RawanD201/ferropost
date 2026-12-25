//! Spintax: `{Hello|Hi|Hey}` picks one option per message.
//!
//! Text inside HTML tags and `<style>`/`<script>` blocks is left alone,
//! braces may nest (the whole block is split on every `|`), options are
//! trimmed and empty ones dropped, and a block without `|` is kept as
//! written. Tags and matching braces are found in one pass, so the work
//! does not explode on a contact attribute full of `{`.

use std::collections::HashMap;

use rand::{Rng, RngExt};

/// Replaces every spintax block with a random option.
pub fn spin(content: &str, rng: &mut impl Rng) -> String {
    if !content.contains('{') || !content.contains('|') {
        return content.to_owned();
    }
    let bytes = content.as_bytes();
    let blocks = blocks(bytes);
    let mut out = String::with_capacity(content.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'<' {
            let skip = raw_block_len(content, i).unwrap_or_else(|| tag_len(content, i));
            out.push_str(&content[i..i + skip]);
            i += skip;
            continue;
        }
        if let Some(&end) = blocks.get(&i)
            && let Some(choice) = choose(&content[i + 1..end], rng)
        {
            out.push_str(choice);
            i = end + 1;
            continue;
        }
        // Copy one whole character (the content is UTF-8).
        let ch_len = content[i..].chars().next().map_or(1, char::len_utf8);
        out.push_str(&content[i..i + ch_len]);
        i += ch_len;
    }
    out
}

/// True when the content has at least one block that would be spun.
pub fn has_spintax(content: &str) -> bool {
    struct First;
    impl rand::TryRng for First {
        type Error = std::convert::Infallible;

        fn try_next_u32(&mut self) -> Result<u32, Self::Error> {
            Ok(0)
        }
        fn try_next_u64(&mut self) -> Result<u64, Self::Error> {
            Ok(0)
        }
        fn try_fill_bytes(&mut self, dest: &mut [u8]) -> Result<(), Self::Error> {
            dest.fill(0);
            Ok(())
        }
    }
    spin(content, &mut First) != content
}

/// Length of a `<style>...</style>` or `<script>...</script>` block
/// starting at `pos`, if one does.
fn raw_block_len(content: &str, pos: usize) -> Option<usize> {
    for tag in ["style", "script"] {
        let rest = &content[pos..];
        let open = format!("<{tag}");
        if rest.len() >= open.len()
            && rest.as_bytes()[..open.len()].eq_ignore_ascii_case(open.as_bytes())
            && rest
                .as_bytes()
                .get(open.len())
                .is_none_or(|b| matches!(b, b'>' | b' ' | b'\t' | b'\n'))
        {
            // Case-insensitive like the opening tag, so `<SCRIPT>` blocks are
            // left alone too.
            let close = format!("</{tag}>");
            if let Some(end) = rest
                .as_bytes()
                .windows(close.len())
                .position(|w| w.eq_ignore_ascii_case(close.as_bytes()))
            {
                return Some(end + close.len());
            }
        }
    }
    None
}

/// Length of the tag starting at `pos` (through `>`, or to the end).
fn tag_len(content: &str, pos: usize) -> usize {
    content[pos..]
        .find('>')
        .map_or(content.len() - pos, |end| end + 1)
}

/// The `{...}` blocks holding a `|`: where each opens, and its closing
/// brace.
fn blocks(bytes: &[u8]) -> HashMap<usize, usize> {
    let mut found = HashMap::new();
    let mut open = Vec::new();
    let mut last_pipe = 0;
    for (i, b) in bytes.iter().enumerate() {
        match b {
            b'{' => open.push(i),
            b'|' => last_pipe = i,
            b'}' => {
                if let Some(start) = open.pop()
                    && last_pipe > start
                {
                    found.insert(start, i);
                }
            }
            _ => {}
        }
    }
    found
}

/// A random option of a block's content, `None` when all are empty.
fn choose<'a>(inner: &'a str, rng: &mut impl Rng) -> Option<&'a str> {
    let options: Vec<&str> = inner
        .split('|')
        .map(str::trim)
        .filter(|o| !o.is_empty())
        .collect();
    (!options.is_empty()).then(|| options[rng.random_range(0..options.len())])
}

#[cfg(test)]
mod tests {
    use super::*;
    use rand::SeedableRng;
    use rand::rngs::StdRng;

    fn spun(content: &str) -> String {
        spin(content, &mut StdRng::seed_from_u64(1))
    }

    #[test]
    fn picks_one_option() {
        for _ in 0..20 {
            let out = spin("{Hello|Hi|Hey} there", &mut rand::rng());
            assert!(["Hello there", "Hi there", "Hey there"].contains(&out.as_str()));
        }
    }

    #[test]
    fn leaves_markup_alone() {
        let html = "<p style=\"color:{red|blue}\">{A|A}</p><style>.x{a|b}</style><SCRIPT>if(x){a|b}</SCRIPT>";
        assert_eq!(
            spun(html),
            "<p style=\"color:{red|blue}\">A</p><style>.x{a|b}</style><SCRIPT>if(x){a|b}</SCRIPT>"
        );
    }

    #[test]
    fn edge_cases() {
        assert_eq!(spun("{no pipe} {|} {a| }"), "{no pipe} {|} a");
        assert_eq!(spun("unclosed {a|b"), "unclosed {a|b");
        assert_eq!(spun("{ {a|a} {x{y}}"), "{ a {x{y}}");
        assert_eq!(spun("héllo {ünï|ünï} ✓"), "héllo ünï ✓");
        assert!(has_spintax("x {a|b}"));
        assert!(!has_spintax(
            "<b>{a|b}</b>".replace("{a|b}", "{ab}").as_str()
        ));
    }

    #[test]
    fn large_input_is_linear() {
        let html = "<td class=\"x\">{a|b}</td>".repeat(50_000);
        let start = std::time::Instant::now();
        let out = spun(&html);
        assert_eq!(out.len(), html.len() - 4 * 50_000);
        assert_eq!(spun(&format!("{}|", "{".repeat(500_000))).len(), 500_001);
        // A second at most; many minutes if it went over the text again and again
        assert!(start.elapsed().as_secs() < 60, "one pass over ~1 MB");
    }
}
