//! Source-built synthetic VWM containers and boundary mutations for issue #33.

use std::collections::BTreeSet;

const FORMS: [[u8; 4]; 3] = [*b"L6PA", *b"L6FS", *b"L6AS"];
pub const AUTHOR: &str = "Éva 🎸";
pub const NOTES: &str = "First\nSecond 漢";
const VERSION: u32 = 0x0310_0000;
const DEVICE: u32 = 0x0007_0004;

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
#[repr(u8)]
pub enum Operation {
    Parse = 0,
    Author = 1,
    Notes = 2,
}

#[derive(Clone, Copy)]
pub enum Expected<'a> {
    Reject,
    Text(&'a str),
    Preset {
        name: &'a str,
        models: usize,
        parameters: usize,
    },
}

pub struct Case<'a> {
    pub class: &'static str,
    pub bytes: Vec<u8>,
    pub operation: Operation,
    pub expected: Expected<'a>,
}

struct Mark {
    tag: [u8; 4],
    region: usize,
    start: usize,
    end: usize,
    parent: Option<usize>,
}

impl Mark {
    fn padded_end(&self) -> usize {
        self.end + ((self.end - self.start) & 1)
    }
}

struct Fixture {
    bytes: Vec<u8>,
    marks: Vec<Mark>,
}

impl Fixture {
    fn new() -> Self {
        Self {
            bytes: Vec::new(),
            marks: Vec::new(),
        }
    }

    fn node(
        &mut self,
        tag: [u8; 4],
        parent: Option<usize>,
        payload: impl FnOnce(&mut Self, usize),
    ) {
        let index = self.marks.len();
        let start = self.bytes.len();
        self.marks.push(Mark {
            tag,
            region: start + 8,
            start,
            end: 0,
            parent,
        });
        self.bytes.extend(tag);
        self.bytes.extend([0; 4]);
        payload(self, index);
        let end = self.bytes.len();
        self.marks[index].end = end;
        put_length(&mut self.bytes, start, end - start - 8);
        if (end - start) & 1 != 0 {
            self.bytes.push(0xa5);
        }
    }

    fn leaf(&mut self, tag: [u8; 4], parent: usize, bytes: &[u8]) {
        self.node(tag, Some(parent), |fixture, _| {
            fixture.bytes.extend_from_slice(bytes)
        });
    }

    fn truncate_leaf(&self, mark: &Mark, size: usize) -> Vec<u8> {
        let mut bytes = self.bytes.clone();
        let padding = (size & 1 != 0).then_some(0xa5);
        let removed = mark.padded_end() - (mark.region + size + (size & 1));
        bytes.splice(mark.region + size..mark.padded_end(), padding);
        put_length(&mut bytes, mark.start, size);
        let mut parent = mark.parent;
        while let Some(index) = parent {
            let ancestor = &self.marks[index];
            put_length(
                &mut bytes,
                ancestor.start,
                ancestor.end - ancestor.region - removed,
            );
            parent = ancestor.parent;
        }
        bytes
    }
}

fn put_length(bytes: &mut [u8], start: usize, value: usize) {
    bytes[start + 4..start + 8].copy_from_slice(&u32::try_from(value).unwrap().to_be_bytes());
}

fn utf16(text: &str) -> Vec<u8> {
    text.encode_utf16().flat_map(u16::to_be_bytes).collect()
}

struct Shape {
    form: [u8; 4],
    layout: usize,
    models: usize,
    name: &'static str,
}

impl Shape {
    fn parameter_count(&self) -> usize {
        self.layout + 1
    }

    fn expected_text(&self) -> (&'static str, &'static str) {
        match self.layout {
            0 => ("", ""),
            1 => ("Ada!", "Notes\n"),
            _ => (AUTHOR, NOTES),
        }
    }

    fn build(&self, bad_metadata: Option<Operation>) -> Fixture {
        let mut info = vec![0; 76];
        info[..4].copy_from_slice(&1_u32.to_be_bytes());
        info[4..8].copy_from_slice(&DEVICE.to_be_bytes());
        let name = utf16(self.name);
        info[8..8 + name.len()].copy_from_slice(&name);
        info[72..76].copy_from_slice(&VERSION.to_be_bytes());
        if self.layout == 2 {
            info.extend([0x90, 0x11]);
        }

        let mut fixture = Fixture::new();
        fixture.node(*b"FORM", None, |f, root| {
            f.bytes.extend(self.form);
            if self.layout == 1 {
                f.leaf(*b"XROT", root, &[0, 1]);
            }
            f.leaf(*b"PINF", root, &info);
            f.node(*b"LIST", Some(root), |f, patch| {
                f.bytes.extend(*b"PATC");
                if self.layout == 2 {
                    f.leaf(*b"XPAT", patch, &[0x31, 0x41, 0x59, 0x26]);
                }
                for index in 0..self.models {
                    f.node(*b"LIST", Some(patch), |f, model| {
                        f.bytes.extend(*b"MODL");
                        let mut minf = Vec::new();
                        minf.extend((0x0311_0004_u32 + index as u32).to_be_bytes());
                        minf.extend((0x0201_0001_u32 + index as u32).to_be_bytes());
                        minf.extend([index as u8, 0, 0, u8::from(index % 2 == 0)]);
                        if self.layout == 2 {
                            minf.extend([0x22, 0x71]);
                        }
                        f.leaf(*b"MINF", model, &minf);
                        for parameter in 0..self.parameter_count() as u32 {
                            let mut parm = Vec::new();
                            parm.extend((0x3f20_0000_u32 + parameter).to_be_bytes());
                            parm.extend(1_u32.to_be_bytes());
                            parm.extend((2.5_f32 + parameter as f32).to_bits().to_be_bytes());
                            if self.layout == 1 {
                                parm.extend([0x45, 0x67]);
                            }
                            f.leaf(*b"PARM", model, &parm);
                        }
                        if self.layout == 3 {
                            f.leaf(*b"XMOD", model, &[0x33, 0x44, 0x55]);
                        }
                    });
                }
            });
            if self.layout != 0 {
                f.node(*b"LIST", Some(root), |f, metadata| {
                    let unicode = self.layout != 1;
                    f.bytes.extend(if unicode { *b"UNFO" } else { *b"INFO" });
                    let (author, notes) = self.expected_text();
                    for (tag, operation, text) in [
                        (*b"IAUT", Operation::Author, author),
                        (*b"ICMT", Operation::Notes, notes),
                    ] {
                        let data = if bad_metadata == Some(operation) {
                            if unicode {
                                vec![0xd8, 0]
                            } else {
                                vec![0xff, 0xfe]
                            }
                        } else if unicode {
                            utf16(text)
                        } else {
                            text.as_bytes().to_vec()
                        };
                        f.leaf(tag, metadata, &data);
                    }
                });
            }
        });
        fixture
    }
}

fn shapes() -> impl Iterator<Item = Shape> {
    FORMS.into_iter().flat_map(|form| {
        (0..4).flat_map(move |layout| {
            (1..=4).map(move |models| Shape {
                form,
                layout,
                models,
                name: [
                    "",
                    "123456789012345678",
                    "1234567890123456789",
                    "123456789012345678901234567890🎸",
                ][models - 1],
            })
        })
    })
}

fn reject(cases: &mut Vec<Case<'static>>, class: &'static str, bytes: Vec<u8>) {
    cases.push(Case {
        class,
        bytes,
        operation: Operation::Parse,
        expected: Expected::Reject,
    });
}

pub fn cases() -> Vec<Case<'static>> {
    let mut cases = Vec::new();
    for shape in shapes() {
        let fixture = shape.build(None);
        cases.push(Case {
            class: if shape.layout == 3 {
                "legal-odd-extension"
            } else {
                "valid-container"
            },
            bytes: fixture.bytes.clone(),
            operation: Operation::Parse,
            expected: Expected::Preset {
                name: shape.name,
                models: shape.models,
                parameters: shape.parameter_count(),
            },
        });
        for declared in [
            0,
            fixture.bytes.len() - 9,
            fixture.bytes.len() - 7,
            u32::MAX as usize,
        ] {
            let mut wrong_length = fixture.bytes.clone();
            put_length(&mut wrong_length, 0, declared);
            reject(&mut cases, "form-length-mismatch", wrong_length);
        }
        let mut unpadded = fixture.bytes.clone();
        unpadded.extend(b"XPAD\0\0\0\x03abc");
        let length = unpadded.len() - 8;
        put_length(&mut unpadded, 0, length);
        reject(&mut cases, "missing-odd-padding", unpadded);
        let mut invalid_name = fixture.bytes.clone();
        let info = fixture
            .marks
            .iter()
            .find(|mark| mark.tag == *b"PINF")
            .unwrap();
        invalid_name[info.region + 8..info.region + 12].copy_from_slice(&[0xd8, 0, 0, 0]);
        reject(&mut cases, "malformed-name", invalid_name);
        let (author, notes) = shape.expected_text();
        for (operation, value) in [(Operation::Author, author), (Operation::Notes, notes)] {
            cases.push(Case {
                class: "metadata-text",
                bytes: fixture.bytes.clone(),
                operation,
                expected: Expected::Text(value),
            });
            if shape.layout != 0 {
                cases.push(Case {
                    class: "malformed-metadata",
                    bytes: shape.build(Some(operation)).bytes,
                    operation,
                    expected: Expected::Reject,
                });
            }
        }

        let mut cuts = BTreeSet::new();
        for mark in &fixture.marks {
            // Exercise each byte of IDs/lengths and fixed fields, plus the
            // chunk's final payload byte and any pad immediately after it.
            cuts.extend(mark.start + 1..=mark.region.min(mark.end));
            if matches!(&mark.tag, b"FORM" | b"LIST" | b"PINF" | b"MINF" | b"PARM") {
                let end = if matches!(&mark.tag, b"FORM" | b"LIST") {
                    mark.region + 4
                } else {
                    mark.end
                };
                cuts.extend(mark.region..end);
            }
            cuts.extend(mark.end.saturating_sub(1)..mark.padded_end());
            let required = match &mark.tag {
                b"PINF" => 76,
                b"MINF" | b"PARM" => 12,
                _ => 0,
            };
            for size in 0..required {
                reject(
                    &mut cases,
                    "short-required-field",
                    fixture.truncate_leaf(mark, size),
                );
            }
            if let Some(parent) = mark.parent {
                let parent = &fixture.marks[parent];
                let mut overrun = fixture.bytes.clone();
                put_length(&mut overrun, mark.start, parent.end - mark.region + 1);
                if parent.tag == *b"LIST"
                    && matches!(
                        &fixture.bytes[parent.region..parent.region + 4],
                        b"INFO" | b"UNFO"
                    )
                {
                    cases.push(Case {
                        class: "metadata-container-overrun",
                        bytes: overrun,
                        operation: Operation::Author,
                        expected: Expected::Reject,
                    });
                } else {
                    reject(&mut cases, "container-overrun", overrun);
                }
                if mark.tag == *b"LIST" {
                    for size in 0..4 {
                        let mut bad_type = fixture.bytes.clone();
                        put_length(&mut bad_type, mark.start, size);
                        reject(&mut cases, "short-container-type", bad_type);
                    }
                }
            }
        }
        for cut in cuts {
            reject(&mut cases, "truncated-file", fixture.bytes[..cut].to_vec());
            if fixture
                .marks
                .iter()
                .any(|mark| mark.parent == Some(0) && mark.start < cut && cut < mark.padded_end())
            {
                let mut repaired = fixture.bytes[..cut].to_vec();
                put_length(&mut repaired, 0, cut - 8);
                reject(&mut cases, "truncated-inner", repaired);
            }
        }
    }
    cases
}

pub fn original_cases() -> Vec<(String, Vec<u8>, bool)> {
    shapes()
        .filter(|shape| [1, 4].contains(&shape.models))
        .map(|shape| {
            (
                format!(
                    "{}-layout{}-models{}",
                    std::str::from_utf8(&shape.form).unwrap(),
                    shape.layout,
                    shape.models
                ),
                shape.build(None).bytes,
                shape.layout == 3,
            )
        })
        .collect()
}
