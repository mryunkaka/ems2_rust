use std::io::{Cursor, Read};

const STREAM_LIMIT: u64 = 16 * 1024 * 1024;
const CHARACTER_LIMIT: usize = 100_000;

fn read_u16(bytes: &[u8], offset: usize) -> Option<u16> {
    Some(u16::from_le_bytes(
        bytes.get(offset..offset.checked_add(2)?)?.try_into().ok()?,
    ))
}

fn read_u32(bytes: &[u8], offset: usize) -> Option<u32> {
    Some(u32::from_le_bytes(
        bytes.get(offset..offset.checked_add(4)?)?.try_into().ok()?,
    ))
}

pub(super) fn extract(bytes: &[u8]) -> Option<String> {
    if bytes.len() as u64 > STREAM_LIMIT || !bytes.starts_with(&[0xd0, 0xcf, 0x11, 0xe0]) {
        return None;
    }
    let mut compound = cfb::CompoundFile::open(Cursor::new(bytes)).ok()?;
    let word = read_stream(&mut compound, "/WordDocument")?;
    if read_u16(&word, 0)? != 0xa5ec || read_u16(&word, 2)? < 0x00c1 {
        return None;
    }
    let flags = read_u16(&word, 10)?;
    if flags & 0x8100 != 0 {
        return None;
    }
    if read_u16(&word, 32)? != 14 || read_u16(&word, 62)? != 22 || read_u16(&word, 152)? < 93 {
        return None;
    }
    let text_length = read_u32(&word, 76)? as usize;
    let clx_offset = read_u32(&word, 0x1a2)? as usize;
    let clx_length = read_u32(&word, 0x1a6)? as usize;
    let table = read_stream(&mut compound, if flags & 0x0200 != 0 { "/1Table" } else { "/0Table" })?;
    let clx = table.get(clx_offset..clx_offset.checked_add(clx_length)?)?;
    piece_text(&word, clx, text_length)
}

fn read_stream(compound: &mut cfb::CompoundFile<Cursor<&[u8]>>, name: &str) -> Option<Vec<u8>> {
    let stream = compound.open_stream(name).ok()?;
    let mut bytes = Vec::new();
    stream.take(STREAM_LIMIT + 1).read_to_end(&mut bytes).ok()?;
    (bytes.len() as u64 <= STREAM_LIMIT).then_some(bytes)
}

fn piece_text(word: &[u8], clx: &[u8], text_length: usize) -> Option<String> {
    let mut offset = 0usize;
    while *clx.get(offset)? == 1 {
        let length = read_u16(clx, offset + 1)? as usize;
        offset = offset.checked_add(3)?.checked_add(length)?;
    }
    if *clx.get(offset)? != 2 {
        return None;
    }
    let length = read_u32(clx, offset + 1)? as usize;
    let start = offset.checked_add(5)?;
    let pieces = clx.get(start..start.checked_add(length)?)?;
    if length < 4 || (length - 4) % 12 != 0 {
        return None;
    }
    let count = (length - 4) / 12;
    let descriptors = (count + 1).checked_mul(4)?;
    let mut characters = Vec::<u16>::new();
    let limit = text_length.min(CHARACTER_LIMIT);
    for index in 0..count {
        let first = read_u32(pieces, index * 4)? as usize;
        let last = read_u32(pieces, (index + 1) * 4)? as usize;
        if last <= first || (index == 0 && first != 0) {
            return None;
        }
        if first >= limit {
            break;
        }
        let size = last.min(limit) - first;
        let location = read_u32(pieces, descriptors + index * 8 + 2)?;
        let compressed = location & 0x4000_0000 != 0;
        let address = (location & 0x3fff_ffff) as usize;
        if compressed {
            let address = address / 2;
            for byte in word.get(address..address.checked_add(size)?)? {
                characters.push(compressed_character(*byte));
            }
        } else {
            let bytes = word.get(address..address.checked_add(size.checked_mul(2)?)?)?;
            characters.extend(bytes.chunks_exact(2).map(|b| u16::from_le_bytes([b[0], b[1]])));
        }
    }
    let text: String = char::decode_utf16(characters)
        .map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER))
        .map(|c| match c {
            '\r' | '\u{b}' | '\u{c}' | '\u{7}' => '\n',
            c if c.is_control() && c != '\t' && c != '\n' => ' ',
            c => c,
        })
        .collect();
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_owned())
}

fn compressed_character(byte: u8) -> u16 {
    match byte {
        0x82 => 0x201a,
        0x83 => 0x0192,
        0x84 => 0x201e,
        0x85 => 0x2026,
        0x86 => 0x2020,
        0x87 => 0x2021,
        0x88 => 0x02c6,
        0x89 => 0x2030,
        0x8a => 0x0160,
        0x8b => 0x2039,
        0x8c => 0x0152,
        0x91 => 0x2018,
        0x92 => 0x2019,
        0x93 => 0x201c,
        0x94 => 0x201d,
        0x95 => 0x2022,
        0x96 => 0x2013,
        0x97 => 0x2014,
        0x98 => 0x02dc,
        0x99 => 0x2122,
        0x9a => 0x0161,
        0x9b => 0x203a,
        0x9c => 0x0153,
        0x9f => 0x0178,
        _ => u16::from(byte),
    }
}
