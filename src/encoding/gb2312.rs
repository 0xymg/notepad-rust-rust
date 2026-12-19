//! GB2312 shares most assignments with GBK. Reject extension rows, holes
//! and incomplete pairs, and handle the two differing punctuation mappings.
use std::borrow::Cow;

fn assigned(lead: u8, trail: u8) -> bool {
    if !(0xa1..=0xfe).contains(&trail) {
        return false;
    }
    match lead {
        0xa1 | 0xa3 | 0xb0..=0xd6 | 0xd8..=0xf7 => true,
        0xa2 => matches!(trail,0xb1..=0xe2|0xe5..=0xee|0xf1..=0xfc),
        0xa4 => trail <= 0xf3,
        0xa5 => trail <= 0xf6,
        0xa6 => matches!(trail,0xa1..=0xb8|0xc1..=0xd8),
        0xa7 => matches!(trail,0xa1..=0xc1|0xd1..=0xf1),
        0xa8 => matches!(trail,0xa1..=0xba|0xc5..=0xe9),
        0xa9 => (0xa4..=0xef).contains(&trail),
        0xd7 => trail <= 0xf9,
        _ => false,
    }
}

fn valid(input: &[u8]) -> bool {
    let mut bytes = input.iter().copied();
    while let Some(lead) = bytes.next() {
        if !lead.is_ascii() && !bytes.next().is_some_and(|b| assigned(lead, b)) {
            return false;
        }
    }
    true
}

pub(super) fn decode(bytes: &[u8]) -> Option<Cow<'_, str>> {
    if !valid(bytes) {
        return None;
    }
    let text = encoding_rs::GBK.decode_without_bom_handling_and_without_replacement(bytes)?;
    if text.contains(['·', '—']) {
        Some(Cow::Owned(text.replace('·', "・").replace('—', "―")))
    } else {
        Some(text)
    }
}

pub(super) fn encode(text: &str) -> Option<Cow<'_, [u8]>> {
    if text.is_ascii() {
        return Some(Cow::Borrowed(text.as_bytes()));
    }
    if text.contains(['·', '—']) {
        return None;
    }
    let adjusted;
    let input = if text.contains(['・', '―']) {
        adjusted = text.replace('・', "·").replace('―', "—");
        &adjusted
    } else {
        text
    };
    let (data, _, loss) = encoding_rs::GBK.encode(input);
    (!loss && valid(&data)).then(|| Cow::Owned(data.into_owned()))
}

#[cfg(test)]
mod tests {
    use super::{decode, encode};
    #[test]
    fn exact_repertoire_and_distinct_punctuation() {
        let mut bytes = Vec::new();
        for lead in 128..=255 {
            for trail in 0..=255 {
                if decode(&[lead, trail]).is_some() {
                    bytes.extend([lead, trail]);
                }
            }
        }
        let text = decode(&bytes).unwrap();
        assert_eq!(text.chars().count(), 7445);
        assert_eq!(encode(&text).unwrap(), bytes);
        assert_eq!(decode(&[0xa1, 0xa4, 0xa1, 0xaa]).unwrap(), "・―");
        for bad in [
            &[0x81, 0x40][..],
            &[0xa2, 0xa1],
            &[0xd7, 0xfa],
            &[0xa1],
            &[0x81, 0x30, 0x81, 0x30],
        ] {
            assert!(decode(bad).is_none());
        }
        for bad in ["丂", "·", "—", "🦀"] {
            assert!(encode(bad).is_none());
        }
    }
}
