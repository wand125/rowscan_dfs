//! Input decoding and answer formatting; no solver state is changed here.
use crate::Puzzle;
use std::collections::BTreeMap;

impl Puzzle {
    /// Decode a puzz.link Numberlink URL, assigning dense pairs in encounter order.
    #[cold]
    pub fn from_url(url: &str) -> Result<Self, String> {
        Self::decode_url(url).map(|(p, _)| p)
    }

    /// Return the puzzle and original numeric labels indexed by dense pair minus one.
    #[cold]
    pub fn decode_url(url: &str) -> Result<(Self, Vec<u16>), String> {
        let encoded = url
            .strip_prefix("p?numlin/")
            .or_else(|| url.strip_prefix("https://puzz.link/p?numlin/"))
            .ok_or("expected a https://puzz.link/p?numlin/ URL or p?numlin/... path")?;
        let fields: Vec<_> = encoded.split('/').collect();
        if fields.len() != 3 {
            return Err("expected width/height/hints".into());
        }
        let dimension = |s: &str| -> Result<usize, String> {
            if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()) {
                return Err("dimensions must be integers in 1..64".into());
            }
            let n = s
                .parse()
                .map_err(|_| "dimensions must be integers in 1..64")?;
            if !(1..=64).contains(&n) {
                return Err("dimensions must be in 1..64".into());
            }
            Ok(n)
        };
        let width = dimension(fields[0])?;
        let height = dimension(fields[1])?;
        let hints = fields[2].as_bytes();
        let mut cells = Vec::with_capacity(width * height);
        let mut i = 0;
        while i < hints.len() {
            let b = hints[i];
            i += 1;
            match b {
                b'g'..=b'z' => cells.resize(cells.len() + usize::from(b - b'f'), 0),
                b'-' | b'+' => {
                    let n = if b == b'-' { 2 } else { 3 };
                    let digits = hints.get(i..i + n).ok_or("malformed extended clue")?;
                    if !digits.iter().all(u8::is_ascii_hexdigit) {
                        return Err("malformed extended clue".into());
                    }
                    let value =
                        u16::from_str_radix(std::str::from_utf8(digits).unwrap(), 16).unwrap();
                    if value < 16 {
                        return Err("extended clue must be at least 16".into());
                    }
                    cells.push(value);
                    i += n;
                }
                b'1'..=b'9' => cells.push(u16::from(b - b'0')),
                b'a'..=b'f' => cells.push(u16::from(b - b'a') + 10),
                _ => return Err(format!("invalid hint character at byte {}", i - 1)),
            }
            if cells.len() > width * height {
                return Err("hints exceed board".into());
            }
        }
        if cells.len() != width * height {
            return Err("hints do not fill board".into());
        }
        Self::from_numbered_cells(width, height, cells)
    }

    fn from_numbered_cells(width: usize, height: usize, mut cells: Vec<u16>) -> Result<(Self, Vec<u16>), String> {
        let mut ids = BTreeMap::new();
        let mut counts = Vec::new();
        let mut values = Vec::new();
        for cell in &mut cells {
            if *cell == 0 {
                continue;
            }
            let next = ids.len() + 1;
            let id = *ids.entry(*cell).or_insert_with(|| {
                values.push(*cell);
                counts.push(0);
                next
            });
            counts[id - 1] += 1;
            *cell = id as u16;
        }
        if values.is_empty() || counts.iter().any(|&n| n != 2) {
            return Err("each clue must occur exactly twice, with at least one pair".into());
        }
        // Pair 255's internal label is the WALL sentinel.
        if values.len() > 254 {
            return Err("at most 254 clue pairs are supported".into());
        }
        Ok((
            Self {
                width,
                height,
                pairs: values.len(),
                cells,
            },
            values,
        ))
    }

    /// Read a completed pzprv3 numlin save in the original board orientation.
    pub fn decode_pzpr_answer(text: &str) -> Result<(Self, Vec<u16>, Vec<u8>), String> {
        let mut rows = text.trim_start_matches('\u{feff}').lines().map(str::trim);
        if rows.next() != Some("pzprv3") || rows.next() != Some("numlin") {
            return Err("expected a pzprv3 numlin save".into());
        }
        fn dimension(row: Option<&str>) -> Result<usize, String> {
            row.and_then(|s| s.parse().ok()).filter(|n| (1..=64).contains(n))
                .ok_or_else(|| "invalid pzprv3 dimension (expected 1..64)".into())
        }
        let height = dimension(rows.next())?;
        let width = dimension(rows.next())?;
        let mut read_row = |length: usize| -> Result<Vec<&str>, String> {
            let fields: Vec<_> = rows.next().ok_or("incomplete pzprv3 board")?.split_whitespace().collect();
            if fields.len() != length { return Err("wrong pzprv3 row length".into()); }
            Ok(fields)
        };
        let mut cells = Vec::with_capacity(width * height);
        for _ in 0..height {
            for field in read_row(width)? {
                let clue = if field == "." { 0 } else {
                    field.parse::<u16>().ok().filter(|n| *n > 0).ok_or("invalid numbered clue")?
                };
                cells.push(clue);
            }
        }
        let (puzzle, values) = Self::from_numbered_cells(width, height, cells)?;
        let mut links = vec![0; width * height];
        // The first block joins left/right neighbors, the second joins up/down.
        for (cols, count, offset, forward, back) in [
            (width - 1, height, 1, 2, 8),
            (width, height - 1, width, 4, 1),
        ] {
            for y in 0..count {
                for (x, token) in read_row(cols)?.into_iter().enumerate() {
                    match token {
                        "1" => {
                            let c = y * width + x;
                            links[c] |= forward;
                            links[c + offset] |= back;
                        }
                        "0" | "-1" => {}
                        _ => return Err("invalid pzprv3 border (expected 0, 1 or -1)".into()),
                    }
                }
            }
        }
        puzzle.validate_solution(&links)?;
        Ok((puzzle, values, links))
    }

    /// The answer.js glyph set, with original clue values right aligned.
    #[cold]
    pub fn answer_text(&self, links: &[u8], values: &[u16]) -> String {
        assert_eq!(links.len(), self.cells.len());
        assert_eq!(values.len(), self.pairs);
        const GLYPHS: [char; 16] = [
            ' ', '│', '─', '└', '│', '│', '┌', '├', '─', '┘', '─', '┴', '┐', '┤', '┬', '┼',
        ];
        let size = values.iter().max().unwrap_or(&0).to_string().len();
        (0..self.height)
            .map(|y| {
                (0..self.width)
                    .map(|x| {
                        let c = y * self.width + x;
                        let text = if self.cells[c] == 0 {
                            GLYPHS[links[c] as usize].to_string()
                        } else {
                            values[self.cells[c] as usize - 1].to_string()
                        };
                        format!("{text:>size$}")
                    })
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    #[cold]
    pub fn answer_json(&self, links: &[u8]) -> String {
        assert_eq!(links.len(), self.cells.len());
        format!(
            "{{\"width\":{},\"height\":{},\"links\":[{}]}}",
            self.width,
            self.height,
            links
                .iter()
                .map(u8::to_string)
                .collect::<Vec<_>>()
                .join(",")
        )
    }

    /// Read the three fields emitted by answer_json, in any order, and check
    /// that the links form a valid (possibly noncanonical) solution of this board.
    pub fn parse_answer_json(&self, text: &str) -> Result<Vec<u8>, String> {
        let mut json = AnswerJson(text);
        let (mut width, mut height, mut links) = (None, None, None);
        json.expect("{")?;
        loop {
            if width.is_none() && json.take("\"width\"") {
                json.expect(":")?;
                width = Some(json.integer()?);
            } else if height.is_none() && json.take("\"height\"") {
                json.expect(":")?;
                height = Some(json.integer()?);
            } else if links.is_none() && json.take("\"links\"") {
                json.expect(":")?;
                json.expect("[")?;
                let mut masks = Vec::with_capacity(self.cells.len());
                if !json.take("]") {
                    loop {
                        let mask = json.integer()?;
                        if mask > 15 || masks.len() == self.cells.len() {
                            return Err("invalid answer links array".into());
                        }
                        masks.push(mask as u8);
                        if json.take("]") {
                            break;
                        }
                        json.expect(",")?;
                    }
                }
                links = Some(masks);
            } else {
                return Err(
                    "expected the answer fields width, height and links exactly once".into(),
                );
            }
            if json.take("}") {
                break;
            }
            json.expect(",")?;
        }
        if !json.rest().is_empty() {
            return Err("unexpected text after answer JSON object".into());
        }
        if width != Some(self.width) || height != Some(self.height) {
            return Err("answer dimensions do not match the puzzle".into());
        }
        let links = links.ok_or("missing answer links")?;
        self.validate_solution(&links)?;
        Ok(links)
    }

    pub(crate) fn validate_solution(&self, links: &[u8]) -> Result<(), String> {
        if links.len() != self.cells.len() {
            return Err("answer must contain one link mask per cell".into());
        }
        let neighbor = |c: usize, d| match d {
            0 => c.checked_sub(self.width),
            1 if c % self.width + 1 < self.width => Some(c + 1),
            2 if c + self.width < links.len() => Some(c + self.width),
            3 if !c.is_multiple_of(self.width) => Some(c - 1),
            _ => None,
        };
        for (c, &mask) in links.iter().enumerate() {
            let degree = mask.count_ones();
            let valid_degree = if self.cells[c] == 0 {
                degree == 0 || degree == 2
            } else {
                degree == 1
            };
            if mask > 15 || !valid_degree {
                return Err(format!("invalid answer degree at cell {c}"));
            }
            for d in 0..4 {
                if mask & (1 << d) != 0 {
                    let n = neighbor(c, d).ok_or("answer edge leaves the board")?;
                    if links[n] & (1 << ((d + 2) % 4)) == 0 {
                        return Err("answer edge is not reciprocal".into());
                    }
                }
            }
        }
        let mut visited = vec![false; links.len()];
        for (start, &pair) in self.cells.iter().enumerate() {
            if pair == 0 || visited[start] {
                continue;
            }
            let mut c = start;
            let mut forward = links[c];
            loop {
                visited[c] = true;
                let d = forward.trailing_zeros() as usize;
                c = neighbor(c, d).unwrap();
                if visited[c] {
                    return Err("answer contains a repeated vertex".into());
                }
                if self.cells[c] != 0 {
                    if self.cells[c] != pair {
                        return Err("answer connects unequal clues".into());
                    }
                    visited[c] = true;
                    break;
                }
                forward = links[c] & !(1 << ((d + 2) % 4));
            }
        }
        if links
            .iter()
            .zip(visited)
            .any(|(&mask, seen)| mask != 0 && !seen)
        {
            return Err("answer contains a clue-free loop".into());
        }
        Ok(())
    }
}

// Only the answer object's literal keys, delimiters and unsigned integers
// are needed. Keep the native crate's dependency-free input contract.
struct AnswerJson<'a>(&'a str);
impl<'a> AnswerJson<'a> {
    fn rest(&self) -> &'a str {
        self.0.trim_start_matches([' ', '\n', '\r', '\t'])
    }
    fn take(&mut self, token: &str) -> bool {
        if let Some(rest) = self.rest().strip_prefix(token) {
            self.0 = rest;
            true
        } else {
            false
        }
    }
    fn expect(&mut self, token: &str) -> Result<(), String> {
        if self.take(token) {
            Ok(())
        } else {
            Err(format!("expected {token} in answer JSON"))
        }
    }
    fn integer(&mut self) -> Result<usize, String> {
        let text = self.rest();
        let end = text.bytes().take_while(u8::is_ascii_digit).count();
        let (digits, rest) = text.split_at(end);
        if digits.len() > 1 && digits.starts_with('0') {
            return Err("invalid leading zero in answer JSON".into());
        }
        self.0 = rest;
        digits
            .parse()
            .map_err(|_| "expected an unsigned integer in answer JSON".into())
    }
}
