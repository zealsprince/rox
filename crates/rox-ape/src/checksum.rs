//! The checksum a frame carries: a CRC-32 over its samples as a WAV file has them.

/// `TABLES[n][byte]` is what a byte does with `n` others behind it.
static TABLES: [[u32; 256]; 8] = tables();

const fn tables() -> [[u32; 256]; 8] {
    let mut tables = [[0; 256]; 8];
    let mut byte = 0;
    while byte < 256 {
        let mut crc = byte as u32;
        let mut bit = 0;
        while bit < 8 {
            crc = crc >> 1 ^ if crc & 1 != 0 { 0xedb8_8320 } else { 0 };
            bit += 1;
        }
        tables[0][byte] = crc;
        byte += 1;
    }
    let mut table = 1;
    while table < 8 {
        let mut byte = 0;
        while byte < 256 {
            let crc = tables[table - 1][byte];
            tables[table][byte] = crc >> 8 ^ tables[0][(crc & 0xff) as usize];
            byte += 1;
        }
        table += 1;
    }
    tables
}

#[derive(Clone, Copy, Debug)]
pub struct Checksum(u32);

impl Checksum {
    pub const START: Checksum = Checksum(u32::MAX);

    pub fn add(&mut self, samples: &[i32], bits: u16) {
        match bits {
            // WAV has these unsigned.
            8 => self.add_as(samples, |s| [s as u8 ^ 0x80]),
            16 => self.add_as(samples, |s| (s as i16).to_le_bytes()),
            24 => self.add_as(samples, |s| {
                let [low, middle, high, _] = s.to_le_bytes();
                [low, middle, high]
            }),
            _ => self.add_as(samples, i32::to_le_bytes),
        }
    }

    fn add_as<const N: usize>(&mut self, samples: &[i32], bytes: impl Fn(i32) -> [u8; N]) {
        // Eight samples of any size fill the tables a whole number of times.
        let (chunks, rest) = samples.as_chunks::<8>();
        for chunk in chunks {
            self.add_bytes(chunk.map(&bytes).as_flattened());
        }
        for sample in rest {
            self.add_bytes(&bytes(*sample));
        }
    }

    fn add_bytes(&mut self, bytes: &[u8]) {
        let (chunks, rest) = bytes.as_chunks::<8>();
        for chunk in chunks {
            let mut chunk = *chunk;
            for (byte, crc) in chunk.iter_mut().zip(self.0.to_le_bytes()) {
                *byte ^= crc;
            }
            self.0 = (chunk.iter().zip(TABLES.iter().rev()))
                .fold(0, |crc, (byte, table)| crc ^ table[usize::from(*byte)]);
        }
        for byte in rest {
            self.0 = self.0 >> 8 ^ TABLES[0][usize::from(self.0 as u8 ^ byte)];
        }
    }

    /// As frames store it, in 31 bits.
    pub fn finish(self) -> u32 {
        !self.0 >> 1
    }
}
