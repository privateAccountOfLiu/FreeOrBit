//! Decode standard and extended menu and dialog captions by layout. Commit
//! only complete records. None of these routines load a resource with Win32.
use super::*;
pub(super) const MENU: u32 = 4;
pub(super) const DIALOG: u32 = 5;

pub(super) fn captions(
    payload: &[u8],
    base: u64,
    kind: u32,
    id: u32,
    language: u32,
    minimum: usize,
) -> Option<Vec<ExtractedString>> {
    let label = if kind == MENU { "RT_MENU" } else { "RT_DIALOG" };
    let mut input = Reader {
        bytes: payload,
        at: 0,
        base,
        minimum,
        items: Vec::new(),
        region: format!("PE {label} #{id} (0x{language:04X})"),
    };
    if kind == MENU {
        input.menu()?;
    } else {
        input.dialog()?;
    }
    let tail = payload.get(input.at..)?;
    (tail.len() <= 3 && tail.iter().all(|b| *b == 0)).then_some(input.items)
}

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
    base: u64,
    minimum: usize,
    items: Vec<ExtractedString>,
    region: String,
}
impl Reader<'_> {
    fn skip(&mut self, n: usize) -> Option<()> {
        self.at = self.at.checked_add(n)?;
        (self.at <= self.bytes.len()).then_some(())
    }
    fn align(&mut self) -> Option<()> {
        self.skip((4 - self.at % 4) % 4)
    }
    fn next(&mut self) -> Option<u16> {
        let value = word(self.bytes, self.at)?;
        self.at += 2;
        Some(value)
    }
    fn text(&mut self, ordinal: bool, emit: bool) -> Option<()> {
        let start = self.at;
        let first = self.next()?;
        if first == 0 {
            return Some(());
        }
        if ordinal && first == 0xffff {
            return self.skip(2);
        }
        while self.next()? != 0 {
            if self.at - start > 8192 {
                return None;
            }
        }
        if emit {
            let bytes = &self.bytes[start..self.at - 2];
            if let Some(item) =
                decoded_item(bytes, self.base + start as u64, self.minimum, &self.region)
            {
                self.items.push(item);
            }
        }
        Some(())
    }
    fn menu(&mut self) -> Option<()> {
        let extended = match self.next()? {
            0 => false,
            1 => true,
            _ => return None,
        };
        let advance = self.next()? as usize;
        if extended && advance < 4 {
            return None;
        }
        self.skip(advance)?;
        let mut parents = Vec::new();
        for _ in 0..4096 {
            if extended {
                self.align()?;
                self.skip(12)?;
            }
            let flags = self.next()?;
            let popup = flags & (if extended { 1 } else { 0x10 }) != 0;
            let last = flags & 0x80 != 0;
            if !extended && !popup {
                self.skip(2)?;
            }
            self.text(false, true)?;
            if popup {
                if extended {
                    self.align()?;
                    self.skip(4)?;
                }
                if parents.len() >= 32 {
                    return None;
                }
                parents.push(last);
            } else if last {
                loop {
                    match parents.pop() {
                        None => return Some(()),
                        Some(false) => break,
                        Some(true) => continue,
                    }
                }
            }
        }
        None
    }
    fn dialog(&mut self) -> Option<()> {
        let extended = word(self.bytes, 2)? == 0xffff;
        if extended && word(self.bytes, 0)? != 1 {
            return None;
        }
        let style = dword(self.bytes, if extended { 12 } else { 0 })?;
        self.skip(if extended { 16 } else { 8 })?;
        let count = self.next()?;
        if count > 4096 {
            return None;
        }
        self.skip(8)?;
        self.text(true, false)?; // menu
        self.text(true, false)?; // class
        self.text(false, true)?;
        if style & 0x40 != 0 {
            self.skip(if extended { 6 } else { 2 })?;
            self.text(false, false)?;
        }
        for _ in 0..count {
            self.align()?;
            self.skip(if extended { 24 } else { 18 })?;
            self.text(true, false)?;
            self.text(true, true)?;
            let extra = self.next()? as usize;
            if extra != 0 {
                self.skip(if extended {
                    extra
                } else {
                    extra.checked_sub(2)?
                })?;
            }
        }
        Some(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn label(data: &mut Vec<u8>, text: &str) {
        for unit in text.encode_utf16().chain([0]) {
            data.extend(unit.to_le_bytes());
        }
    }
    #[test]
    fn nested_menus_and_extended_popups_obey_alignment_and_truncation() {
        for extended in [false, true] {
            let mut data = if extended {
                vec![1, 0, 4, 0, 0, 0, 0, 0]
            } else {
                vec![0; 4]
            };
            if extended {
                data.extend([0; 12]);
            }
            data.extend(if extended { [0x81, 0] } else { [0x90, 0] });
            label(&mut data, "文件(&F)");
            if extended {
                data.resize(data.len().next_multiple_of(4) + 4 + 12, 0);
                data.extend([0x80, 0]);
            } else {
                data.extend([0x80, 0, 2, 0]);
            }
            let start = data.len();
            label(&mut data, "打开(&O)\tCtrl+O");
            let items = captions(&data, 222, MENU, 1, 0x804, 2).unwrap();
            assert_eq!(items.len(), 2);
            assert_eq!(items[1].offset, 222 + start as u64);
            assert_eq!(items[1].value, "打开(&O)\tCtrl+O");
            for end in 0..data.len() {
                assert!(captions(&data[..end], 0, MENU, 1, 0, 2).is_none());
            }
        }
    }
    #[test]
    fn control_class_font_and_creation_data_are_not_captions() {
        for extended in [false, true] {
            let mut data = if extended {
                vec![1, 0, 255, 255]
            } else {
                vec![]
            };
            data.resize(if extended { 26 } else { 18 }, 0);
            data[if extended { 12 } else { 0 }] = 0x40;
            data[if extended { 16 } else { 8 }] = 1;
            data.extend([0; 4]);
            label(&mut data, "窗口名称");
            data.resize(data.len() + if extended { 6 } else { 2 }, 0);
            label(&mut data, "Example Font");
            data.resize(
                data.len().next_multiple_of(4) + if extended { 24 } else { 18 },
                0,
            );
            data.extend([255, 255, 128, 0]);
            label(&mut data, "确定(&Y)");
            data.extend(if extended {
                [4, 0, 65, 66, 67, 68]
            } else {
                [6, 0, 65, 66, 67, 68]
            });
            let values = captions(&data, 0, DIALOG, 42, 0x804, 2).unwrap();
            assert_eq!(
                values.iter().map(|s| s.value.as_str()).collect::<Vec<_>>(),
                ["窗口名称", "确定(&Y)"]
            );
            data.pop();
            assert!(captions(&data, 0, DIALOG, 42, 0x804, 2).is_none());
        }
    }
}
