use std::io::{Cursor, Read};

use calamine::{DataType, Reader as SpreadsheetReader, Xls, XlsOptions, Xlsx};
use quick_xml::{Reader, events::Event};
use serde::Serialize;

#[derive(Serialize)]
pub(crate) struct SheetPreview {
    name: String,
    rows: Vec<Vec<String>>,
    truncated: bool,
}

pub(crate) fn spreadsheet_preview(extension: &str, bytes: &[u8]) -> Option<Vec<SheetPreview>> {
    if bytes.len() > 10 * 1024 * 1024 {
        return None;
    }
    let mut sheets = Vec::new();
    if extension == "xls" {
        let mut options = XlsOptions::default();
        options.max_cells = 100_000;
        let mut workbook = Xls::new_with_options(Cursor::new(bytes), options).ok()?;
        let names = workbook.sheet_names();
        if names.len() > 30 {
            return None;
        }
        for name in names {
            let range = workbook.worksheet_range(&name).ok()?;
            let mut preview = SheetBuilder::new(name);
            let (start_row, start_col) = range.start().unwrap_or((0, 0));
            for (row, col, cell) in range.used_cells() {
                preview.cell(start_row + row as u32, start_col + col as u32, cell.to_string());
            }
            sheets.push(preview.finish());
        }
    } else if extension == "xlsx" {
        let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).ok()?;
        if archive.len() > 1000 {
            return None;
        }
        let mut size = 0u64;
        for index in 0..archive.len() {
            size = size.checked_add(archive.by_index(index).ok()?.size())?;
            if size > 32 * 1024 * 1024 {
                return None;
            }
        }
        let mut workbook = Xlsx::new(Cursor::new(bytes)).ok()?;
        let names = workbook.sheet_names();
        if names.len() > 30 {
            return None;
        }
        let mut count = 0usize;
        for name in names {
            let mut preview = SheetBuilder::new(name.clone());
            let mut reader = workbook.worksheet_cells_reader(&name).ok()?;
            while let Some(cell) = reader.next_cell().ok()? {
                count += 1;
                if count > 100_000 {
                    preview.truncated = true;
                    break;
                }
                let (row, col) = cell.get_position();
                let value: calamine::Data = cell.get_value().clone().into();
                preview.cell(row, col, value.to_string());
            }
            sheets.push(preview.finish());
            if count > 100_000 {
                break;
            }
        }
    } else {
        return None;
    }
    (!sheets.is_empty()).then_some(sheets)
}

struct SheetBuilder {
    preview: SheetPreview,
    truncated: bool,
}

impl SheetBuilder {
    fn new(name: String) -> Self {
        Self {
            preview: SheetPreview {
                name,
                rows: Vec::new(),
                truncated: false,
            },
            truncated: false,
        }
    }

    fn cell(&mut self, row: u32, col: u32, value: String) {
        if row >= 300 || col >= 40 {
            self.truncated = true;
            return;
        }
        let row = row as usize;
        let col = col as usize;
        if self.preview.rows.len() <= row {
            self.preview.rows.resize_with(row + 1, Vec::new);
        }
        if self.preview.rows[row].len() <= col {
            self.preview.rows[row].resize(col + 1, String::new());
        }
        self.preview.rows[row][col] = value.chars().take(1000).collect();
    }

    fn finish(mut self) -> SheetPreview {
        self.preview.truncated = self.truncated;
        self.preview
    }
}

const TEXT_LIMIT: usize = 100_000;
const XML_LIMIT: u64 = 8 * 1024 * 1024;
const ARCHIVE_LIMIT: u64 = 16 * 1024 * 1024;

pub(crate) fn extract(extension: &str, bytes: &[u8]) -> Option<String> {
    let text = match extension {
        "pdf" => pdf_text(bytes)?,
        "xls" => xls_text(bytes)?,
        "doc" => super::legacy_word::extract(bytes)?,
        "docx" | "xlsx" | "odt" => office_text(extension, bytes)?,
        "txt" | "md" | "csv" | "json" | "xml" | "log" | "ini" => std::str::from_utf8(bytes).ok()?.to_owned(),
        _ => return None,
    };
    let text = text.trim();
    (!text.is_empty()).then(|| text.chars().take(TEXT_LIMIT).collect())
}

fn xls_text(bytes: &[u8]) -> Option<String> {
    if bytes.len() > 10 * 1024 * 1024 || !bytes.starts_with(&[0xd0, 0xcf, 0x11, 0xe0]) {
        return None;
    }
    let mut options = XlsOptions::default();
    options.max_cells = 100_000;
    let mut workbook = Xls::new_with_options(Cursor::new(bytes), options).ok()?;
    let sheets = workbook.sheet_names().to_owned();
    if sheets.len() > 200 {
        return None;
    }
    let mut text = String::new();
    for sheet in sheets {
        let range = workbook.worksheet_range(&sheet).ok()?;
        for row in range.rows() {
            for cell in row.iter().filter(|cell| !cell.is_empty()) {
                text.push_str(&cell.to_string());
                text.push('\t');
                if text.len() >= TEXT_LIMIT {
                    return Some(text);
                }
            }
            text.push('\n');
        }
    }
    Some(text)
}

fn pdf_text(bytes: &[u8]) -> Option<String> {
    let options = lopdf::LoadOptions {
        max_decompressed_size: Some(XML_LIMIT as usize),
        ..Default::default()
    };
    let document = lopdf::Document::load_mem_with_options(bytes, options).ok()?;
    let mut text = String::new();
    for page in document.get_pages().keys().take(100) {
        let page_text = document.extract_text_with_limit(&[*page], XML_LIMIT as usize).ok()?;
        text.push_str(&page_text);
        text.push('\n');
        if text.len() >= TEXT_LIMIT {
            break;
        }
    }
    Some(text)
}

fn office_text(extension: &str, bytes: &[u8]) -> Option<String> {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).ok()?;
    if archive.len() > 2000 {
        return None;
    }
    let mut names = archive
        .file_names()
        .filter_map(Result::ok)
        .filter(|name| match extension {
            "docx" => name.as_ref() == "word/document.xml",
            "odt" => name.as_ref() == "content.xml",
            "xlsx" => {
                name.as_ref() == "xl/sharedStrings.xml"
                    || (name.starts_with("xl/worksheets/sheet") && name.ends_with(".xml"))
            }
            _ => false,
        })
        .map(|name| name.into_owned())
        .collect::<Vec<_>>();
    names.sort();
    let mut text = String::new();
    let mut total = 0;
    for name in names {
        let file = archive.by_name(&name).ok()?;
        if file.size() > XML_LIMIT || total + file.size() > ARCHIVE_LIMIT {
            return None;
        }
        let mut xml = String::new();
        file.take(XML_LIMIT + 1).read_to_string(&mut xml).ok()?;
        if xml.len() as u64 > XML_LIMIT {
            return None;
        }
        total += xml.len() as u64;
        xml_text(&xml, extension, &mut text)?;
        if text.len() >= TEXT_LIMIT {
            break;
        }
    }
    Some(text)
}

fn xml_text(xml: &str, extension: &str, output: &mut String) -> Option<()> {
    let mut reader = Reader::from_str(xml);
    let mut depth = 0usize;
    let mut active_depth = None;
    loop {
        match reader.read_event().ok()? {
            Event::Start(tag) => {
                depth += 1;
                let name = tag.local_name();
                let selected = match extension {
                    "docx" => name.as_ref() == "t",
                    "xlsx" => matches!(name.as_ref(), "t" | "v"),
                    "odt" => matches!(name.as_ref(), "p" | "h"),
                    _ => false,
                };
                if selected && active_depth.is_none() {
                    active_depth = Some(depth);
                }
            }
            Event::End(tag) => {
                if active_depth == Some(depth) {
                    if extension == "xlsx" || extension == "odt" {
                        output.push(' ');
                    }
                    active_depth = None;
                }
                if extension == "docx" && tag.local_name().as_ref() == "p" {
                    output.push('\n');
                }
                depth = depth.checked_sub(1)?;
            }
            Event::Text(value) if active_depth.is_some() => output.push_str(&value.xml10_content()),
            Event::CData(value) if active_depth.is_some() => output.push_str(&value.xml10_content()),
            Event::GeneralRef(value) if active_depth.is_some() => {
                if let Some(character) = value.resolve_char_ref().ok()? {
                    output.push(character);
                } else {
                    output.push(match value.as_ref() {
                        "amp" => '&',
                        "lt" => '<',
                        "gt" => '>',
                        "quot" => '"',
                        "apos" => '\'',
                        _ => return None,
                    });
                }
            }
            Event::DocType(_) => return None,
            Event::Eof => break,
            _ => {}
        }
        if output.len() >= TEXT_LIMIT {
            break;
        }
    }
    Some(())
}
