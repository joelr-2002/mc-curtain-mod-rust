//! Lo justo para saber qué partes de un PNG se ven. El juego enseña a los mods las texturas de los bloques,
//! pero no las de los estandartes: esas hay que leerlas de sus archivos.

/// Los puntos de lado que puede tener una imagen.
const EDGE: usize = 2048;

/// El ancho de una imagen y lo opaco que es cada punto, de arriba abajo. Las entrelazadas no se leen.
pub fn alpha(file: &[u8]) -> Option<(usize, Vec<u8>)> {
    let mut rest = file.strip_prefix(b"\x89PNG\r\n\x1a\n")?;
    let (mut head, mut clear, mut data): (&[u8], &[u8], Vec<u8>) = (&[], &[], Vec::new());
    loop {
        let size = u32::from_be_bytes(*rest.first_chunk()?) as usize;
        let (kind, body) = rest.get(4..size.checked_add(12)?)?.split_first_chunk()?;
        let body = &body[..size];
        match kind {
            b"IHDR" => head = body,
            b"tRNS" => clear = body,
            b"IDAT" => data.extend_from_slice(body),
            b"IEND" => break,
            _ => {}
        }
        rest = &rest[size + 12..];
    }
    let (size, &[depth, kind, 0, 0, 0]) = head.split_at_checked(8)? else {
        return None;
    };
    let edge = |n: usize| Some(u32::from_be_bytes(*size[n..].first_chunk()?) as usize);
    let (width, height, depth) = (edge(0)?, edge(4)?, usize::from(depth));
    let channels = match kind {
        0 | 3 => 1,
        4 => 2,
        2 => 3,
        6 => 4,
        _ => return None,
    };
    if !(1..=EDGE).contains(&width) || !(1..=EDGE).contains(&height) || !matches!(depth, 1 | 2 | 4 | 8 | 16) {
        return None;
    }
    let line = (width * channels * depth).div_ceil(8);
    // Los dos primeros bytes solo dicen cómo está comprimida.
    let rows = unfilter(&inflate(data.get(2..)?, (line + 1) * height)?, line, (channels * depth).div_ceil(8))?;
    let value = |x: usize, y: usize, channel: usize| {
        let bit = (x * channels + channel) * depth;
        let at = y * line + bit / 8;
        match depth {
            16 => usize::from(u16::from_be_bytes([rows[at], rows[at + 1]])),
            _ => usize::from(rows[at]) >> (8 - depth - bit % 8) & ((1 << depth) - 1),
        }
    };
    let opaque = |x: usize, y: usize| match kind {
        // Lo que no está en la tabla es opaco.
        3 => clear.get(value(x, y, 0)).copied().unwrap_or(u8::MAX),
        // Un solo color puede ser transparente.
        0 | 2 => {
            let is_clear = clear.len() == 2 * channels
                && (0..channels).all(|n| usize::from(u16::from_be_bytes([clear[2 * n], clear[2 * n + 1]])) == value(x, y, n));
            if is_clear { 0 } else { u8::MAX }
        }
        _ => (value(x, y, channels - 1) * usize::from(u8::MAX) / ((1 << depth) - 1)) as u8,
    };
    if rows.len() != line * height {
        return None;
    }
    Some((width, (0..width * height).map(|n| opaque(n % width, n / width)).collect()))
}

/// Deshace los filtros de cada fila, que guardan cada byte según el de su izquierda, a `step`, y el de arriba.
fn unfilter(data: &[u8], line: usize, step: usize) -> Option<Vec<u8>> {
    let mut rows: Vec<u8> = Vec::with_capacity(data.len());
    for (y, row) in data.chunks_exact(line + 1).enumerate() {
        for (x, byte) in row[1..].iter().enumerate() {
            let at = rows.len();
            let left = if x >= step { rows[at - step] } else { 0 };
            let above = if y > 0 { rows[at - line] } else { 0 };
            let corner = if x >= step && y > 0 { rows[at - line - step] } else { 0 };
            let guess = match row[0] {
                0 => 0,
                1 => left,
                2 => above,
                3 => left.midpoint(above),
                4 => {
                    let near = |n: u8| (i32::from(left) + i32::from(above) - i32::from(corner) - i32::from(n)).abs();
                    [left, above, corner].into_iter().min_by_key(|n| near(*n))?
                }
                _ => return None,
            };
            rows.push(byte.wrapping_add(guess));
        }
    }
    Some(rows)
}

/// En qué orden vienen los largos de los códigos que cifran los demás.
const ORDER: [usize; 19] = [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15];

/// Extiende unos datos comprimidos con DEFLATE, si no pasan de `limit` bytes.
fn inflate(data: &[u8], limit: usize) -> Option<Vec<u8>> {
    let mut bits = Bits { data, at: 0 };
    let mut out = Vec::new();
    loop {
        let is_last = bits.take(1)? == 1;
        match bits.take(2)? {
            // Sin comprimir.
            0 => {
                let start = bits.at.div_ceil(8);
                let (size, body) = data.get(start..)?.split_first_chunk::<4>()?;
                let size = usize::from(u16::from_le_bytes([size[0], size[1]]));
                out.extend_from_slice(body.get(..size)?);
                bits.at = (start + 4 + size) * 8;
            }
            // Con los códigos de siempre.
            1 => {
                let lengths: Vec<usize> = [(8, 144), (9, 112), (7, 24), (8, 8)]
                    .into_iter()
                    .flat_map(|(length, count)| std::iter::repeat_n(length, count))
                    .collect();
                bits.copy(&mut out, &Code::new(&lengths), &Code::new(&[5; 30]), limit)?;
            }
            // Con los suyos.
            2 => {
                let (values, distances, count) = (bits.take(5)? + 257, bits.take(5)? + 1, bits.take(4)? + 4);
                let mut lengths = [0; 19];
                for n in &ORDER[..count] {
                    lengths[*n] = bits.take(3)?;
                }
                let code = Code::new(&lengths);
                let mut lengths = Vec::new();
                while lengths.len() < values + distances {
                    let (length, count) = match code.read(&mut bits)? {
                        16 => (*lengths.last()?, 3 + bits.take(2)?),
                        17 => (0, 3 + bits.take(3)?),
                        18 => (0, 11 + bits.take(7)?),
                        length => (length, 1),
                    };
                    lengths.extend(std::iter::repeat_n(length, count));
                }
                let (values, distances) = lengths.split_at(values);
                bits.copy(&mut out, &Code::new(values), &Code::new(distances), limit)?;
            }
            _ => return None,
        }
        if out.len() > limit {
            return None;
        }
        if is_last {
            return Some(out);
        }
    }
}

/// Unos datos leídos bit a bit, y por cuál van.
struct Bits<'a> {
    data: &'a [u8],
    at: usize,
}

impl Bits<'_> {
    fn take(&mut self, count: usize) -> Option<usize> {
        let mut value = 0;
        for n in 0..count {
            let byte = usize::from(*self.data.get(self.at / 8)?);
            value |= (byte >> (self.at % 8) & 1) << n;
            self.at += 1;
        }
        Some(value)
    }

    /// Lee un bloque: bytes sueltos y copias de lo que ya ha salido.
    fn copy(&mut self, out: &mut Vec<u8>, values: &Code, distances: &Code, limit: usize) -> Option<()> {
        while out.len() <= limit {
            match values.read(self)? {
                value @ 0..256 => out.push(value as u8),
                256 => return Some(()),
                285 => self.repeat(out, 258, distances)?,
                value => {
                    let size = 3 + self.amount(value - 257, 4)?;
                    self.repeat(out, size, distances)?;
                }
            }
        }
        None
    }

    fn repeat(&mut self, out: &mut Vec<u8>, size: usize, distances: &Code) -> Option<()> {
        let distance = distances.read(self)?;
        let start = out.len().checked_sub(1 + self.amount(distance, 2)?)?;
        for n in start..start + size {
            out.push(out[n]);
        }
        Some(())
    }

    /// La cantidad de un código. Los primeros son exactos; después, cada `each` códigos llevan un bit más.
    fn amount(&mut self, code: usize, each: usize) -> Option<usize> {
        if code < 2 * each {
            return Some(code);
        }
        let extra = code / each - 1;
        Some(((each + code % each) << extra) + self.take(extra)?)
    }
}

/// Un código de Huffman: cuántos valores hay de cada largo, y los valores por orden de largo.
struct Code {
    counts: [usize; 16],
    values: Vec<usize>,
}

impl Code {
    /// El de unos valores, dado lo que mide cada uno; cero si no se usa.
    fn new(lengths: &[usize]) -> Self {
        let mut counts = [0; 16];
        for length in lengths {
            counts[*length] += 1;
        }
        let mut values: Vec<usize> = (0..lengths.len()).filter(|n| lengths[*n] > 0).collect();
        values.sort_by_key(|n| lengths[*n]);
        Self { counts, values }
    }

    fn read(&self, bits: &mut Bits<'_>) -> Option<usize> {
        let (mut code, mut first, mut before) = (0, 0, 0);
        for count in &self.counts[1..] {
            code = 2 * code + bits.take(1)?;
            first *= 2;
            let n = code.checked_sub(first)?;
            if n < *count {
                return self.values.get(before + n).copied();
            }
            before += count;
            first += count;
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Una imagen sin comprimir. Cada fila empieza por su filtro.
    fn image(width: u8, [depth, kind]: [u8; 2], clear: &[u8], rows: &[&[u8]]) -> Vec<u8> {
        let mut file = b"\x89PNG\r\n\x1a\n".to_vec();
        let mut chunk = |kind: &[u8; 4], body: &[u8]| {
            file.extend((body.len() as u32).to_be_bytes());
            file.extend(kind);
            file.extend(body);
            file.extend([0; 4]);
        };
        chunk(b"IHDR", &[0, 0, 0, width, 0, 0, 0, rows.len() as u8, depth, kind, 0, 0, 0]);
        chunk(b"tRNS", clear);
        let data = rows.concat();
        let [low, high] = (data.len() as u16).to_le_bytes();
        // Repartida en dos trozos, como hacen algunos programas.
        chunk(b"IDAT", &[0x78, 1, 1, low]);
        chunk(b"IDAT", &[&[high, !low, !high], data.as_slice()].concat());
        chunk(b"IEND", &[]);
        file
    }

    #[test]
    fn every_kind_of_image_is_read() {
        let gray = image(3, [8, 4], &[], &[&[0, 9, 0, 9, 128, 9, 255]]);
        assert_eq!(alpha(&gray), Some((3, vec![0, 128, 255])));
        let deep = image(2, [16, 6], &[], &[&[0, 1, 1, 2, 2, 3, 3, 0, 0, 1, 1, 2, 2, 3, 3, 255, 255]]);
        assert_eq!(alpha(&deep), Some((2, vec![0, 255])));
        let palette = image(5, [2, 3], &[0, 100], &[&[0, 0b0001_1011, 0b0100_0000]]);
        assert_eq!(alpha(&palette), Some((5, vec![0, 100, 255, 255, 100])));
        let keyed = image(9, [1, 0], &[0, 0], &[&[0, 0b1010_0000, 0b1000_0000]]);
        assert_eq!(alpha(&keyed), Some((9, vec![255, 0, 255, 0, 0, 0, 0, 0, 255])));
        let color = image(2, [8, 2], &[0, 1, 0, 2, 0, 3], &[&[0, 1, 2, 3, 1, 2, 4]]);
        assert_eq!(alpha(&color), Some((2, vec![0, 255])));
        assert_eq!(alpha(&image(1, [8, 0], &[], &[&[0, 0]])), Some((1, vec![255])));
    }

    #[test]
    fn every_filter_is_undone() {
        // Dos bytes por punto; la opacidad es el segundo.
        let rows: [&[u8]; 5] = [
            &[0, 1, 10, 1, 20, 1, 30],
            &[1, 1, 10, 0, 10, 0, 10],
            &[2, 0, 1, 0, 2, 0, 3],
            &[3, 0, 5, 0, 5, 0, 5],
            &[4, 0, 1, 0, 1, 0, 200],
        ];
        // En la última fila, la vecina más cercana a la cuenta es siempre la de arriba: 10 + 1, 21 + 1 y 32 + 200.
        assert_eq!(
            alpha(&image(3, [8, 4], &[], &rows)),
            Some((3, vec![10, 20, 30, 10, 20, 30, 11, 22, 33, 10, 21, 32, 11, 22, 232]))
        );
    }

    #[test]
    fn every_kind_of_block_is_inflated() {
        let text: Vec<u8> = (0..600_usize).map(|n| b'a' + (n * n % 23 % 7) as u8 + (n / 100) as u8).collect();
        for data in [&include_bytes!("../tests/bloque_fijo.bin")[..], include_bytes!("../tests/bloque_propio.bin")] {
            assert_eq!(inflate(data, text.len()).as_ref(), Some(&text));
            assert_eq!(inflate(data, text.len() - 1), None);
            assert!((0..data.len()).all(|end| inflate(&data[..end], text.len()).is_none()));
        }
    }

    #[test]
    fn a_real_file_is_read() {
        // El icono, que es todo opaco.
        let (width, points) = alpha(include_bytes!("../icon.png")).unwrap();
        assert!(width >= 64 && points == vec![255; width * width]);
    }

    #[test]
    fn broken_files_are_refused() {
        let good = image(3, [8, 4], &[], &[&[0, 9, 0, 9, 128, 9, 255]]);
        assert!((0..good.len() - 4).all(|end| alpha(&good[..end]).is_none()));
        assert_eq!(alpha(&image(3, [8, 4], &[], &[&[0, 9, 0, 9, 128, 9]])), None);
        assert_eq!(alpha(&image(3, [8, 4], &[], &[&[9, 9, 0, 9, 128, 9, 255]])), None);
        assert_eq!(alpha(&image(0, [8, 4], &[], &[&[0]])), None);
        assert_eq!(alpha(&image(1, [3, 4], &[], &[&[0, 0]])), None);
    }
}
