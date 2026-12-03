//! Circuito, protoboard y formato JSON (el mismo que usan los agentes de IA).
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

/// Columnas de una placa normal (valor por defecto).
pub const COLS: i32 = 30;
/// Máximo de columnas que admite el simulador (placas grandes).
pub const MAX_COLS: i32 = 60;
/// Máximo de placas que se pueden poner en fila.
pub const MAX_TABLEROS: u8 = 3;
/// Separación en unidades de dibujo entre el borde de una placa y la siguiente.
pub const BOARD_OFFSET: f32 = 64.0;

/// Un orificio de la protoboard. Filas 0..10 = a..j.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Hole {
    Main {
        board: u8,
        row: u8,
        col: i32,
    },
    Rail {
        board: u8,
        top: bool,
        plus: bool,
        col: i32,
    },
}

/// Grupo de orificios conectados por dentro de la placa.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Strip {
    Column { board: u8, top: bool, col: i32 },
    Rail { board: u8, top: bool, plus: bool },
}

impl Hole {
    /// Acepta "a1", "t+5", "b-12" y, para la segunda o tercera placa, "a1@2", "t+5@3".
    pub fn parse(s: &str) -> Option<Hole> {
        let s = s.trim().to_lowercase();
        let (body, board) = match s.split_once('@') {
            Some((b, n)) => (b, n.parse::<u8>().ok()?),
            None => (s.as_str(), 1),
        };
        if !(1..=MAX_TABLEROS).contains(&board) {
            return None;
        }
        let b = body.as_bytes();
        if b.len() >= 3 && (b[0] == b't' || b[0] == b'b') && (b[1] == b'+' || b[1] == b'-') {
            let col: i32 = body[2..].parse().ok()?;
            return (1..=MAX_COLS).contains(&col).then_some(Hole::Rail {
                board,
                top: b[0] == b't',
                plus: b[1] == b'+',
                col,
            });
        }
        if b.len() >= 2 && (b'a'..=b'j').contains(&b[0]) {
            let col: i32 = body[1..].parse().ok()?;
            return (1..=MAX_COLS).contains(&col).then_some(Hole::Main {
                board,
                row: b[0] - b'a',
                col,
            });
        }
        None
    }
    pub fn name(&self) -> String {
        match *self {
            Hole::Main { board, row, col } => {
                let h = format!("{}{}", (b'a' + row) as char, col);
                if board > 1 {
                    format!("{h}@{board}")
                } else {
                    h
                }
            }
            Hole::Rail {
                board,
                top,
                plus,
                col,
            } => {
                let h = format!(
                    "{}{}{}",
                    if top { 't' } else { 'b' },
                    if plus { '+' } else { '-' },
                    col
                );
                if board > 1 {
                    format!("{h}@{board}")
                } else {
                    h
                }
            }
        }
    }
    pub fn describe(&self) -> String {
        let placa = match self.board() {
            1 => String::new(),
            b => format!("placa {b}, "),
        };
        match *self {
            Hole::Main { row, col, .. } => {
                format!("{placa}fila {}, columna {}", (b'a' + row) as char, col)
            }
            Hole::Rail { top, plus, col, .. } => format!(
                "{placa}riel {} {} ({}), posición {}",
                if plus { "positivo +" } else { "negativo -" },
                if top { "superior" } else { "inferior" },
                if plus { "línea roja" } else { "línea azul" },
                col
            ),
        }
    }
    pub fn strip(&self) -> Strip {
        match *self {
            Hole::Main { board, row, col } => Strip::Column {
                board,
                top: row < 5,
                col,
            },
            Hole::Rail {
                board, top, plus, ..
            } => Strip::Rail { board, top, plus },
        }
    }
    pub fn col(&self) -> i32 {
        match *self {
            Hole::Main { col, .. } | Hole::Rail { col, .. } => col,
        }
    }
    pub fn board(&self) -> u8 {
        match *self {
            Hole::Main { board, .. } | Hole::Rail { board, .. } => board,
        }
    }
    pub fn all(tableros: u8, columnas: i32) -> Vec<Hole> {
        let mut v = Vec::new();
        for board in 1..=tableros.max(1) {
            for col in 1..=columnas.max(1) {
                for row in 0..10u8 {
                    v.push(Hole::Main { board, row, col });
                }
                for (top, plus) in [(true, true), (true, false), (false, false), (false, true)] {
                    v.push(Hole::Rail {
                        board,
                        top,
                        plus,
                        col,
                    });
                }
            }
        }
        v
    }
}

/// Posición de un orificio en unidades de la placa (1 unidad = 2,54 mm).
pub fn hole_xy(h: Hole) -> (f32, f32) {
    let bx = (h.board().saturating_sub(1)) as f32 * BOARD_OFFSET;
    match h {
        Hole::Main { row, col, .. } => (
            bx + col as f32 + 1.0,
            if row < 5 {
                4.0 + row as f32
            } else {
                6.0 + row as f32
            },
        ),
        Hole::Rail { top, plus, col, .. } => (
            bx + col as f32 + 1.0,
            match (top, plus) {
                (true, true) => 1.0,
                (true, false) => 2.0,
                (false, false) => 17.0,
                (false, true) => 18.0,
            },
        ),
    }
}

pub fn board_width(columnas: i32) -> f32 {
    columnas as f32 + 3.0
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Gate {
    And,
    Or,
    Xor,
    Nand,
    Nor,
    Not,
}

impl Gate {
    pub fn eval(self, i: &[bool]) -> bool {
        match self {
            Gate::And => i.iter().all(|x| *x),
            Gate::Or => i.iter().any(|x| *x),
            Gate::Xor => i.iter().filter(|x| **x).count() % 2 == 1,
            Gate::Nand => !i.iter().all(|x| *x),
            Gate::Nor => !i.iter().any(|x| *x),
            Gate::Not => !i[0],
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ChipFunc {
    Gates(Gate),
    Decoder3To8,
    Adder4,
    Adder4Legacy,
    Bcd7Seg,
    Mux8,
    Mux2x4,
    Comparator4,
}

pub struct ChipInfo {
    pub modelo: &'static str,
    pub nombre: &'static str,
    pub pines: u8,
    pub vcc: u8,
    pub gnd: u8,
    pub func: ChipFunc,
    /// (pines de entrada, pin de salida) de cada compuerta.
    pub gates: &'static [(&'static [u8], u8)],
    /// Nombres de los pines que no son alimentación.
    pub pin_names: &'static [(u8, &'static str)],
}

const QUAD: &[(&[u8], u8)] = &[(&[1, 2], 3), (&[4, 5], 6), (&[9, 10], 8), (&[12, 13], 11)];
const NOR4: &[(&[u8], u8)] = &[(&[2, 3], 1), (&[5, 6], 4), (&[8, 9], 10), (&[11, 12], 13)];
const HEX: &[(&[u8], u8)] = &[
    (&[1], 2),
    (&[3], 4),
    (&[5], 6),
    (&[9], 8),
    (&[11], 10),
    (&[13], 12),
];

pub const CHIPS: &[ChipInfo] = &[
    ChipInfo {
        modelo: "74HC08",
        nombre: "4 compuertas AND",
        pines: 14,
        vcc: 14,
        gnd: 7,
        func: ChipFunc::Gates(Gate::And),
        gates: QUAD,
        pin_names: &[],
    },
    ChipInfo {
        modelo: "74HC32",
        nombre: "4 compuertas OR",
        pines: 14,
        vcc: 14,
        gnd: 7,
        func: ChipFunc::Gates(Gate::Or),
        gates: QUAD,
        pin_names: &[],
    },
    ChipInfo {
        modelo: "74HC86",
        nombre: "4 compuertas XOR",
        pines: 14,
        vcc: 14,
        gnd: 7,
        func: ChipFunc::Gates(Gate::Xor),
        gates: QUAD,
        pin_names: &[],
    },
    ChipInfo {
        modelo: "74HC00",
        nombre: "4 compuertas NAND",
        pines: 14,
        vcc: 14,
        gnd: 7,
        func: ChipFunc::Gates(Gate::Nand),
        gates: QUAD,
        pin_names: &[],
    },
    ChipInfo {
        modelo: "74HC02",
        nombre: "4 compuertas NOR",
        pines: 14,
        vcc: 14,
        gnd: 7,
        func: ChipFunc::Gates(Gate::Nor),
        gates: NOR4,
        pin_names: &[],
    },
    ChipInfo {
        modelo: "74HC04",
        nombre: "6 inversores NOT",
        pines: 14,
        vcc: 14,
        gnd: 7,
        func: ChipFunc::Gates(Gate::Not),
        gates: HEX,
        pin_names: &[],
    },
    ChipInfo {
        modelo: "74138",
        nombre: "decodificador 3 a 8",
        pines: 16,
        vcc: 16,
        gnd: 8,
        func: ChipFunc::Decoder3To8,
        gates: &[],
        pin_names: &[
            (1, "A"),
            (2, "B"),
            (3, "C"),
            (4, "/G2A"),
            (5, "/G2B"),
            (6, "G1"),
            (7, "/Y7"),
            (9, "/Y6"),
            (10, "/Y5"),
            (11, "/Y4"),
            (12, "/Y3"),
            (13, "/Y2"),
            (14, "/Y1"),
            (15, "/Y0"),
        ],
    },
    ChipInfo {
        modelo: "74283",
        nombre: "sumador binario de 4 bits",
        pines: 16,
        vcc: 16,
        gnd: 8,
        func: ChipFunc::Adder4,
        gates: &[],
        pin_names: &[
            (1, "S2"),
            (2, "B2"),
            (3, "A2"),
            (4, "S1"),
            (5, "A1"),
            (6, "B1"),
            (7, "C0"),
            (9, "C4"),
            (10, "S4"),
            (11, "B4"),
            (12, "A4"),
            (13, "S3"),
            (14, "A3"),
            (15, "B3"),
        ],
    },
    ChipInfo {
        modelo: "7483",
        nombre: "sumador binario de 4 bits (patillaje antiguo)",
        pines: 16,
        vcc: 5,
        gnd: 12,
        func: ChipFunc::Adder4Legacy,
        gates: &[],
        pin_names: &[
            (1, "A4"),
            (2, "S3"),
            (3, "A3"),
            (4, "B3"),
            (6, "S2"),
            (7, "B2"),
            (8, "A2"),
            (9, "S1"),
            (10, "A1"),
            (11, "B1"),
            (13, "C0"),
            (14, "C4"),
            (15, "S4"),
            (16, "B4"),
        ],
    },
    ChipInfo {
        modelo: "7448",
        nombre: "decodificador BCD a 7 segmentos",
        pines: 16,
        vcc: 16,
        gnd: 8,
        func: ChipFunc::Bcd7Seg,
        gates: &[],
        pin_names: &[
            (1, "B"),
            (2, "C"),
            (3, "/LT"),
            (4, "/BI/RBO"),
            (5, "/RBI"),
            (6, "D"),
            (7, "A"),
            (9, "e"),
            (10, "d"),
            (11, "c"),
            (12, "b"),
            (13, "a"),
            (14, "g"),
            (15, "f"),
        ],
    },
    ChipInfo {
        modelo: "74151",
        nombre: "multiplexor 8 a 1",
        pines: 16,
        vcc: 16,
        gnd: 8,
        func: ChipFunc::Mux8,
        gates: &[],
        pin_names: &[
            (1, "D3"),
            (2, "D2"),
            (3, "D1"),
            (4, "D0"),
            (5, "Y"),
            (6, "W"),
            (7, "/G"),
            (9, "C"),
            (10, "B"),
            (11, "A"),
            (12, "D7"),
            (13, "D6"),
            (14, "D5"),
            (15, "D4"),
        ],
    },
    ChipInfo {
        modelo: "74157",
        nombre: "cuadruple multiplexor 2 a 1",
        pines: 16,
        vcc: 16,
        gnd: 8,
        func: ChipFunc::Mux2x4,
        gates: &[],
        pin_names: &[
            (1, "S"),
            (2, "1A"),
            (3, "1B"),
            (4, "1Y"),
            (5, "2A"),
            (6, "2B"),
            (7, "2Y"),
            (9, "3Y"),
            (10, "3B"),
            (11, "3A"),
            (12, "4Y"),
            (13, "4B"),
            (14, "4A"),
            (15, "/E"),
        ],
    },
    ChipInfo {
        modelo: "7485",
        nombre: "comparador de magnitud de 4 bits",
        pines: 16,
        vcc: 16,
        gnd: 8,
        func: ChipFunc::Comparator4,
        gates: &[],
        pin_names: &[
            (1, "B3"),
            (2, "A<B"),
            (3, "A=B"),
            (4, "A>B"),
            (5, "A>B"),
            (6, "A=B"),
            (7, "A<B"),
            (9, "B0"),
            (10, "A0"),
            (11, "B1"),
            (12, "A1"),
            (13, "A2"),
            (14, "B2"),
            (15, "A3"),
        ],
    },
];

/// Acepta la familia 74HC, 74LS y 74HCT (mismo patillaje y misma función a 5 V).
pub fn chip_info(m: &str) -> Option<&'static ChipInfo> {
    let m = m.trim().to_ascii_uppercase().replace([' ', '-'], "");
    CHIPS.iter().find(|c| {
        c.modelo.eq_ignore_ascii_case(&m)
            || match c.modelo {
                "74HC08" => matches!(m.as_str(), "7408" | "74LS08" | "74HCT08" | "SN74LS08"),
                "74HC32" => matches!(m.as_str(), "7432" | "74LS32" | "74HCT32" | "SN74LS32"),
                "74HC86" => matches!(m.as_str(), "7486" | "74LS86" | "74HCT86" | "SN74LS86"),
                "74HC00" => matches!(m.as_str(), "7400" | "74LS00" | "74HCT00"),
                "74HC02" => matches!(m.as_str(), "7402" | "74LS02" | "74HCT02"),
                "74HC04" => matches!(m.as_str(), "7404" | "74LS04" | "74HCT04" | "SN74LS04"),
                "74138" => matches!(m.as_str(), "74HC138" | "74LS138"),
                "74283" => matches!(m.as_str(), "74HC283" | "74LS283"),
                "7483" => matches!(m.as_str(), "74HC83" | "74LS83" | "74LS83A" | "SN74LS83AN"),
                "7448" => matches!(m.as_str(), "74HC48" | "74LS48" | "74LS48N" | "SN74LS48N"),
                "74151" => matches!(m.as_str(), "74HC151" | "74LS151"),
                "74157" => matches!(m.as_str(), "74HC157" | "74LS157"),
                "7485" => matches!(m.as_str(), "74HC85" | "74LS85"),
                _ => false,
            }
    })
}

impl ChipInfo {
    pub fn input_pins(&self) -> Vec<u8> {
        match self.func {
            ChipFunc::Gates(_) => self
                .gates
                .iter()
                .flat_map(|(ins, _)| ins.iter().copied())
                .collect(),
            ChipFunc::Decoder3To8 => vec![1, 2, 3, 4, 5, 6],
            ChipFunc::Adder4 => vec![5, 3, 14, 12, 6, 2, 15, 11, 7],
            ChipFunc::Adder4Legacy => vec![10, 8, 3, 1, 11, 7, 4, 16, 13],
            ChipFunc::Bcd7Seg => vec![7, 1, 2, 6, 3, 4, 5],
            ChipFunc::Mux8 => vec![4, 3, 2, 1, 15, 14, 13, 12, 11, 10, 9, 7],
            ChipFunc::Mux2x4 => vec![1, 15, 2, 3, 5, 6, 11, 10, 14, 13],
            ChipFunc::Comparator4 => vec![10, 12, 13, 15, 9, 11, 14, 1, 2, 3, 4],
        }
    }

    pub fn output_pins(&self) -> Vec<u8> {
        match self.func {
            ChipFunc::Gates(_) => self.gates.iter().map(|(_, out)| *out).collect(),
            ChipFunc::Decoder3To8 => vec![15, 14, 13, 12, 11, 10, 9, 7],
            ChipFunc::Adder4 => vec![4, 1, 13, 10, 9],
            ChipFunc::Adder4Legacy => vec![9, 6, 2, 15, 14],
            ChipFunc::Bcd7Seg => vec![13, 12, 11, 10, 9, 15, 14],
            ChipFunc::Mux8 => vec![5, 6],
            ChipFunc::Mux2x4 => vec![4, 7, 9, 12],
            ChipFunc::Comparator4 => vec![5, 6, 7],
        }
    }

    pub fn pin_fn(&self, pin: u8) -> String {
        if pin == self.vcc {
            return "VCC (+)".into();
        }
        if pin == self.gnd {
            return "GND (-)".into();
        }
        if let Some((_, name)) = self.pin_names.iter().find(|(p, _)| *p == pin) {
            let kind = if self.output_pins().contains(&pin) {
                "salida"
            } else {
                "entrada"
            };
            return format!("{kind} {name}");
        }
        for (i, (ins, out)) in self.gates.iter().enumerate() {
            if *out == pin {
                return format!("salida de la compuerta {}", i + 1);
            }
            if let Some(k) = ins.iter().position(|p| *p == pin) {
                return format!("entrada {} de la compuerta {}", ["A", "B"][k], i + 1);
            }
        }
        "sin uso".into()
    }

    pub fn pinout(&self) -> String {
        if !self.gates.is_empty() {
            return self
                .gates
                .iter()
                .enumerate()
                .map(|(i, (ins, out))| {
                    let ins: Vec<String> = ins.iter().map(|p| p.to_string()).collect();
                    let ent = if ins.len() == 1 {
                        format!("entrada {}", ins[0])
                    } else {
                        format!("entradas {}", ins.join(" y "))
                    };
                    format!("compuerta {}: {} → salida {}", i + 1, ent, out)
                })
                .collect::<Vec<_>>()
                .join("; ");
        }
        self.pin_names
            .iter()
            .map(|(p, n)| format!("pin {p}: {n}"))
            .collect::<Vec<_>>()
            .join("; ")
    }

    /// Evalúa el chip completo. `v[p]` es el nivel lógico del pin `p`.
    pub fn eval(&self, v: &[bool; 17]) -> Vec<(u8, bool)> {
        match self.func {
            ChipFunc::Gates(_) => self
                .gates
                .iter()
                .map(|(ins, out)| {
                    let ins: Vec<bool> = ins.iter().map(|p| v[*p as usize]).collect();
                    (
                        *out,
                        match self.func {
                            ChipFunc::Gates(g) => g.eval(&ins),
                            _ => false,
                        },
                    )
                })
                .collect(),
            ChipFunc::Decoder3To8 => {
                let enabled = v[6] && !v[4] && !v[5];
                let n = v[1] as usize + 2 * v[2] as usize + 4 * v[3] as usize;
                [15u8, 14, 13, 12, 11, 10, 9, 7]
                    .iter()
                    .enumerate()
                    .map(|(i, p)| (*p, !(enabled && i == n)))
                    .collect()
            }
            ChipFunc::Adder4 | ChipFunc::Adder4Legacy => {
                let (ap, bp, sp, c0, c4) = if self.func == ChipFunc::Adder4 {
                    ([5u8, 3, 14, 12], [6u8, 2, 15, 11], [4u8, 1, 13, 10], 7, 9)
                } else {
                    ([10u8, 8, 3, 1], [11u8, 7, 4, 16], [9u8, 6, 2, 15], 13, 14)
                };
                let a = bits(v, &ap);
                let b = bits(v, &bp);
                let total = a + b + v[c0 as usize] as usize;
                let mut out: Vec<(u8, bool)> = sp
                    .iter()
                    .enumerate()
                    .map(|(i, p)| (*p, (total >> i) & 1 == 1))
                    .collect();
                out.push((c4, total > 15));
                out
            }
            ChipFunc::Bcd7Seg => {
                let code = bits(v, &[7, 1, 2, 6]);
                let segs = [13u8, 12, 11, 10, 9, 15, 14];
                let blank = !v[4] || (code == 0 && !v[5]);
                let lamps = !v[3];
                let pat = if lamps {
                    "abcdefg"
                } else if blank {
                    ""
                } else {
                    match code {
                        0 => "abcdef",
                        1 => "bc",
                        2 => "abdeg",
                        3 => "abcdg",
                        4 => "bcfg",
                        5 => "acdfg",
                        6 => "acdefg",
                        7 => "abc",
                        8 => "abcdefg",
                        9 => "abcdfg",
                        10 => "abcdef",
                        11 => "bc",
                        12 => "abdeg",
                        13 => "abcdg",
                        14 => "bcfg",
                        _ => "acdfg",
                    }
                };
                "abcdefg"
                    .chars()
                    .zip(segs)
                    .map(|(ch, p)| (p, pat.contains(ch)))
                    .collect()
            }
            ChipFunc::Mux8 => {
                let d = [4u8, 3, 2, 1, 15, 14, 13, 12];
                if v[7] {
                    vec![(5, false), (6, true)]
                } else {
                    let n = v[11] as usize + 2 * v[10] as usize + 4 * v[9] as usize;
                    let y = v[d[n] as usize];
                    vec![(5, y), (6, !y)]
                }
            }
            ChipFunc::Mux2x4 => {
                let a = [2u8, 5, 11, 14];
                let b = [3u8, 6, 10, 13];
                let y = [4u8, 7, 9, 12];
                (0..4)
                    .map(|i| {
                        let out = !v[15]
                            && if v[1] {
                                v[b[i] as usize]
                            } else {
                                v[a[i] as usize]
                            };
                        (y[i], out)
                    })
                    .collect()
            }
            ChipFunc::Comparator4 => {
                let a = bits(v, &[10, 12, 13, 15]);
                let b = bits(v, &[9, 11, 14, 1]);
                if a == b {
                    vec![(5, v[4]), (6, v[3]), (7, v[2])]
                } else {
                    vec![(5, a > b), (6, false), (7, a < b)]
                }
            }
        }
    }
}

fn bits(v: &[bool; 17], pins: &[u8]) -> usize {
    pins.iter()
        .enumerate()
        .map(|(i, p)| (v[*p as usize] as usize) << i)
        .sum()
}

/// Orificio del pin `pin` de un chip DIP de `pines` patas.
pub fn chip_pin_hole(board: u8, col: i32, pin: u8, pines: u8) -> Hole {
    let half = pines / 2;
    if pin <= half {
        Hole::Main {
            board,
            row: 5,
            col: col + pin as i32 - 1,
        }
    } else {
        Hole::Main {
            board,
            row: 4,
            col: col + pines as i32 - pin as i32,
        }
    }
}

/// Orificios de un bloque DIP de 4 posiciones: las 4 patas de la fila e (arriba)
/// y las 4 de la fila f (abajo), en las mismas columnas.
pub fn dip_holes(board: u8, col: i32) -> Vec<Hole> {
    (0..8)
        .map(|k| Hole::Main {
            board,
            row: if k < 4 { 4 } else { 5 },
            col: col + (k % 4),
        })
        .collect()
}

/// Orificios del display de 1.2" (10 pines) a partir del pin g (arriba a la izquierda).
/// Orden lógico del vector: a, b, c, d, e, f, g, común 1, común 2, dp.
/// Fila de arriba: g f común a b. Fila de abajo (4 filas más abajo): e d común c dp.
pub fn display_pin_holes(board: u8, row: u8, col: i32) -> Vec<Hole> {
    let h = |r: u8, c: i32| Hole::Main {
        board,
        row: r,
        col: c,
    };
    vec![
        h(row, col + 3),     // a
        h(row, col + 4),     // b
        h(row + 4, col + 3), // c
        h(row + 4, col + 1), // d
        h(row + 4, col),     // e
        h(row, col + 1),     // f
        h(row, col),         // g
        h(row, col + 2),     // común 1
        h(row + 4, col + 2), // común 2
        h(row + 4, col + 4), // dp
    ]
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Hash, PartialOrd, Ord)]
#[serde(rename_all = "lowercase")]
pub enum Tipo {
    #[serde(alias = "bateria", alias = "power", alias = "battery")]
    Fuente,
    #[serde(alias = "resistor")]
    Resistencia,
    Led,
    #[serde(alias = "ic", alias = "compuerta", alias = "integrado")]
    Chip,
    #[serde(alias = "switch")]
    Interruptor,
    /// Bloque DIP de 4 interruptores que cruza el canal central (fila e <-> fila f).
    #[serde(alias = "dip", alias = "bloque", alias = "dipswitch")]
    Dip,
    #[serde(alias = "pot")]
    Potenciometro,
    #[serde(alias = "condensador", alias = "cap")]
    Capacitor,
    #[serde(alias = "boton", alias = "pushbutton")]
    Pulsador,
    #[serde(alias = "wire", alias = "puente", alias = "jumper")]
    Cable,
    #[serde(
        alias = "display",
        alias = "7seg",
        alias = "segmentos",
        alias = "sevenseg"
    )]
    Display,
    #[serde(alias = "etiqueta", alias = "label", alias = "net", alias = "red")]
    Etiqueta,
}

impl Tipo {
    pub fn prefix(self) -> &'static str {
        match self {
            Tipo::Fuente => "F",
            Tipo::Resistencia => "R",
            Tipo::Led => "D",
            Tipo::Chip => "U",
            Tipo::Interruptor => "S",
            Tipo::Dip => "SW",
            Tipo::Potenciometro => "P",
            Tipo::Capacitor => "C",
            Tipo::Pulsador => "B",
            Tipo::Cable => "W",
            Tipo::Display => "DS",
            Tipo::Etiqueta => "L",
        }
    }
    pub fn nombre(self) -> &'static str {
        match self {
            Tipo::Fuente => "Fuente de alimentación",
            Tipo::Resistencia => "Resistencia",
            Tipo::Led => "LED",
            Tipo::Chip => "Chip lógico",
            Tipo::Interruptor => "Interruptor",
            Tipo::Dip => "Bloque DIP de 4 interruptores",
            Tipo::Potenciometro => "Potenciómetro",
            Tipo::Capacitor => "Capacitor",
            Tipo::Pulsador => "Pulsador momentáneo",
            Tipo::Cable => "Cable",
            Tipo::Display => "Display de 7 segmentos",
            Tipo::Etiqueta => "Etiqueta de red",
        }
    }
}

fn is_false(b: &bool) -> bool {
    !*b
}

fn sin_posiciones(p: &[bool; 4]) -> bool {
    p.iter().all(|x| !*x)
}

fn default_columnas() -> i32 {
    COLS
}

fn default_tableros() -> u8 {
    1
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Comp {
    #[serde(default)]
    pub id: String,
    pub tipo: Tipo,
    pub pines: Vec<String>,
    /// Ohmios (resistencia/potenciómetro), voltios (fuente) o microfaradios (capacitor).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub valor: Option<f64>,
    /// Fuente: corriente máxima que puede entregar, en amperios.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub amperios: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub modelo: Option<String>,
    /// Nombre de la red para las etiquetas (p. ej. "p1", "S2", "GND").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nombre: Option<String>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub cerrado: bool,
    /// Bloque DIP: estado de sus 4 posiciones (true = ON, une fila e con fila f).
    #[serde(default, skip_serializing_if = "sin_posiciones")]
    pub posiciones: [bool; 4],
    /// Potenciómetro: posición del cursor, 0.0 a 1.0.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub posicion: Option<f64>,
    /// Pulsador: verdadero solo mientras se mantiene presionado.
    #[serde(default, skip_serializing_if = "is_false")]
    pub presionado: bool,
    /// Cable: puntos de quiebre de su recorrido. Fuente: esquina de su caja si se movió.
    /// (unidades de placa)
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub puntos: Vec<[f32; 2]>,
    /// Carpeta donde se agrupa, con subcarpetas separadas por "/" (p. ej. "Ecuaciones/F1").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub carpeta: Option<String>,
}

impl Comp {
    pub fn nuevo(id: &str, tipo: Tipo, pines: &[&str]) -> Comp {
        Comp {
            id: id.into(),
            tipo,
            pines: pines.iter().map(|s| s.to_string()).collect(),
            valor: None,
            amperios: None,
            color: None,
            modelo: None,
            nombre: None,
            cerrado: false,
            posiciones: [false; 4],
            posicion: None,
            presionado: false,
            puntos: Vec::new(),
            carpeta: None,
        }
    }
    pub(crate) fn v(mut self, x: f64) -> Self {
        self.valor = Some(x);
        self
    }
    fn c(mut self, s: &str) -> Self {
        self.color = Some(s.into());
        self
    }
    fn m(mut self, s: &str) -> Self {
        self.modelo = Some(s.into());
        self
    }
    #[cfg(test)]
    pub fn n(mut self, s: &str) -> Self {
        self.nombre = Some(s.into());
        self
    }
    fn on(mut self) -> Self {
        self.cerrado = true;
        self
    }
    pub fn ohmios(&self) -> f64 {
        self.valor.unwrap_or(330.0)
    }
    pub fn posicion(&self) -> f64 {
        self.posicion.unwrap_or(0.5).clamp(0.0, 1.0)
    }
    pub fn voltios(&self) -> f64 {
        self.valor.unwrap_or(5.0)
    }
    pub fn amperios(&self) -> f64 {
        self.amperios.unwrap_or(1.0)
    }
    pub fn microfaradios(&self) -> f64 {
        self.valor.unwrap_or(100.0)
    }
    pub fn color_or(&self, d: &str) -> String {
        self.color
            .clone()
            .unwrap_or_else(|| d.into())
            .trim()
            .to_lowercase()
    }
    pub fn red(&self) -> String {
        self.nombre.clone().unwrap_or_default().trim().to_string()
    }

    /// Bloque DIP: posiciones cerradas. Cada una une la pata k (fila e) con la 4+k (fila f).
    pub fn dip_cerradas(&self) -> Vec<usize> {
        (0..4).filter(|&k| self.posiciones[k]).collect()
    }

    /// Orificios que ocupa, en orden de pines (chip: pines 1..14).
    pub fn holes(&self) -> Result<Vec<Hole>, String> {
        if self.tipo == Tipo::Chip {
            let m = self.modelo.clone().unwrap_or_default();
            let Some(info) = chip_info(&m) else {
                let l: Vec<&str> = CHIPS.iter().map(|c| c.modelo).collect();
                return Err(format!(
                    "{}: modelo de chip desconocido '{}' (usa {})",
                    self.id,
                    m,
                    l.join(", ")
                ));
            };
            let p = self
                .pines
                .first()
                .ok_or(format!("{}: falta el orificio del pin 1", self.id))?;
            let (board, col) = match Hole::parse(p) {
                Some(Hole::Main { board, col, .. }) => (board, col),
                _ => {
                    return Err(format!(
                        "{}: '{}' no sirve para el pin 1; usa un orificio de la fila f, p. ej. f10",
                        self.id, p
                    ))
                }
            };
            let max = MAX_COLS - (info.pines as i32 / 2 - 1);
            if col > max {
                return Err(format!(
                    "{}: el chip no cabe; el pin 1 debe estar en la columna {} o antes",
                    self.id, max
                ));
            }
            return Ok((1..=info.pines)
                .map(|p| chip_pin_hole(board, col, p, info.pines))
                .collect());
        }
        if self.tipo == Tipo::Display {
            if self.pines.len() == 1 {
                let (board, row, col) = match Hole::parse(&self.pines[0]) {
                    Some(Hole::Main { board, row, col }) => (board, row, col),
                    _ => {
                        return Err(format!(
                        "{}: '{}' no sirve para el pin g; usa un orificio de la placa, p. ej. c20",
                        self.id, self.pines[0]
                    ))
                    }
                };
                if col + 4 > MAX_COLS {
                    return Err(format!(
                        "{}: el display no cabe; el pin g debe estar en la columna {} o antes",
                        self.id,
                        MAX_COLS - 4
                    ));
                }
                if row + 4 > 9 {
                    return Err(format!(
                        "{}: el display no cabe; el pin g debe estar en la fila {} o antes",
                        self.id,
                        (b'a' + 5) as char
                    ));
                }
                return Ok(display_pin_holes(board, row, col));
            }
            if self.pines.len() != 8 {
                return Err(format!(
                    "{}: un display necesita 1 orificio (pin g del módulo de 10 pines) u 8 pines (modelo antiguo: a, b, c, d, e, f, g y común)",
                    self.id
                ));
            }
            let mut v = Vec::new();
            for p in &self.pines {
                v.push(Hole::parse(p).ok_or(format!(
                    "{}: el orificio '{}' no existe (ejemplos válidos: a1, j30, t+5, b-12, a1@2)",
                    self.id, p
                ))?);
            }
            if v.iter().collect::<HashSet<_>>().len() != v.len() {
                return Err(format!(
                    "{}: los 8 pines del display deben ir en orificios distintos",
                    self.id
                ));
            }
            return Ok(v);
        }
        if matches!(self.tipo, Tipo::Potenciometro | Tipo::Pulsador | Tipo::Dip) {
            let n = match self.tipo {
                Tipo::Potenciometro => 3,
                Tipo::Dip => 8,
                _ => 2,
            };
            if self.pines.len() != n {
                return Err(format!(
                    "{}: {} necesita exactamente {n} orificios",
                    self.id,
                    self.tipo.nombre()
                ));
            }
            let mut v = Vec::new();
            for p in &self.pines {
                v.push(Hole::parse(p).ok_or(format!(
                    "{}: el orificio '{}' no existe (ejemplos válidos: a1, j30, t+5, b-12, a1@2)",
                    self.id, p
                ))?);
            }
            if v.iter().collect::<HashSet<_>>().len() != v.len() {
                return Err(format!(
                    "{}: los {n} pines deben ir en orificios distintos",
                    self.id
                ));
            }
            return Ok(v);
        }
        if self.tipo == Tipo::Etiqueta {
            if self.pines.len() != 1 {
                return Err(format!(
                    "{}: una etiqueta necesita exactamente 1 orificio",
                    self.id
                ));
            }
            return Ok(vec![Hole::parse(&self.pines[0]).ok_or(format!(
                "{}: el orificio '{}' no existe (ejemplos válidos: a1, j30, t+5, b-12, a1@2)",
                self.id, self.pines[0]
            ))?]);
        }
        if self.pines.len() != 2 {
            return Err(format!(
                "{}: un(a) {} necesita exactamente 2 pines",
                self.id,
                self.tipo.nombre()
            ));
        }
        let mut v = Vec::new();
        for p in &self.pines {
            v.push(Hole::parse(p).ok_or(format!(
                "{}: el orificio '{}' no existe (ejemplos válidos: a1, j30, t+5, b-12, a1@2)",
                self.id, p
            ))?);
        }
        if v[0] == v[1] {
            return Err(format!(
                "{}: las dos patas no pueden ir en el mismo orificio",
                self.id
            ));
        }
        Ok(v)
    }

    pub fn pin_label(&self, i: usize) -> String {
        match self.tipo {
            Tipo::Fuente => ["positivo (+)", "negativo (-)"][i.min(1)].into(),
            Tipo::Led => ["ánodo (+, pata larga)", "cátodo (-, pata corta)"][i.min(1)].into(),
            Tipo::Chip => match chip_info(self.modelo.as_deref().unwrap_or("")) {
                Some(info) => format!("pin {}: {}", i + 1, info.pin_fn(i as u8 + 1)),
                None => format!("pin {}", i + 1),
            },
            Tipo::Display => {
                let l: &[&str] = if self.pines.len() != 8 {
                    &[
                        "segmento a",
                        "segmento b",
                        "segmento c",
                        "segmento d",
                        "segmento e",
                        "segmento f",
                        "segmento g",
                        "común 1 (cátodo, -)",
                        "común 2 (cátodo, -)",
                        "punto decimal (dp)",
                    ]
                } else {
                    &[
                        "segmento a",
                        "segmento b",
                        "segmento c",
                        "segmento d",
                        "segmento e",
                        "segmento f",
                        "segmento g",
                        "común (cátodo, -)",
                    ]
                };
                l[i.min(l.len() - 1)].into()
            }
            Tipo::Potenciometro => ["extremo A", "cursor", "extremo B"][i.min(2)].into(),
            Tipo::Capacitor => format!("terminal {}", i + 1),
            Tipo::Dip => format!(
                "posición {}, fila {}",
                i % 4 + 1,
                if i < 4 { "e" } else { "f" }
            ),
            Tipo::Pulsador => format!("contacto {}", i + 1),
            Tipo::Etiqueta => format!("red «{}»", self.red()),
            Tipo::Cable => format!("extremo {}", i + 1),
            _ => format!("pata {}", i + 1),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Circuito {
    #[serde(default)]
    pub nombre: String,
    #[serde(default = "default_columnas")]
    pub columnas: i32,
    #[serde(default = "default_tableros")]
    pub tableros: u8,
    #[serde(default)]
    pub componentes: Vec<Comp>,
    /// Desplazamiento (x, y) de cada placa respecto a su lugar inicial, en unidades de placa.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub posiciones: Vec<[f32; 2]>,
    /// Carpetas creadas (también las vacías).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub carpetas: Vec<String>,
    /// Carpetas ocultas: sus piezas no se dibujan (pero se siguen simulando).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ocultas: Vec<String>,
}

impl Default for Circuito {
    fn default() -> Self {
        Circuito {
            nombre: String::new(),
            columnas: COLS,
            tableros: 1,
            componentes: Vec::new(),
            posiciones: Vec::new(),
            carpetas: Vec::new(),
            ocultas: Vec::new(),
        }
    }
}

/// ¿La carpeta `c` es `f` o está dentro de `f`?
pub fn dentro(c: &str, f: &str) -> bool {
    c == f || c.starts_with(&format!("{f}/"))
}

impl Circuito {
    /// Todas las carpetas (creadas o usadas por piezas), con sus carpetas padre, ordenadas.
    pub fn todas_carpetas(&self) -> Vec<String> {
        let mut v: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
        for f in self
            .carpetas
            .iter()
            .chain(self.componentes.iter().filter_map(|c| c.carpeta.as_ref()))
        {
            let mut acc = String::new();
            for parte in f.split('/').map(str::trim).filter(|p| !p.is_empty()) {
                if !acc.is_empty() {
                    acc.push('/');
                }
                acc.push_str(parte);
                v.insert(acc.clone());
            }
        }
        v.into_iter().collect()
    }
    /// Ids de las piezas de la carpeta `f` y sus subcarpetas.
    pub fn contenido(&self, f: &str) -> Vec<String> {
        self.componentes
            .iter()
            .filter(|c| c.carpeta.as_deref().is_some_and(|x| dentro(x, f)))
            .map(|c| c.id.clone())
            .collect()
    }
    pub fn oculta(&self, c: &Comp) -> bool {
        c.carpeta
            .as_deref()
            .is_some_and(|x| self.ocultas.iter().any(|f| dentro(x, f)))
    }
    pub fn validate(&self) -> Vec<String> {
        let mut errs = Vec::new();
        if !(8..=MAX_COLS).contains(&self.columnas) {
            errs.push(format!(
                "El circuito debe tener entre 8 y {MAX_COLS} columnas por placa (tiene {}).",
                self.columnas
            ));
        }
        if !(1..=MAX_TABLEROS).contains(&self.tableros) {
            errs.push(format!(
                "El circuito debe tener entre 1 y {MAX_TABLEROS} placas (tiene {}).",
                self.tableros
            ));
        }
        let mut ids = HashSet::new();
        let mut used: HashMap<Hole, String> = HashMap::new();
        for c in &self.componentes {
            if !ids.insert(c.id.clone()) {
                errs.push(format!("id repetido: {}", c.id));
            }
            if c.tipo == Tipo::Resistencia && c.ohmios() <= 0.0 {
                errs.push(format!("{}: el valor (ohmios) debe ser mayor que 0", c.id));
            }
            if c.tipo == Tipo::Fuente && !(0.5..=24.0).contains(&c.voltios()) {
                errs.push(format!("{}: el voltaje debe estar entre 0,5 y 24 V", c.id));
            }
            if c.tipo == Tipo::Fuente && !(0.01..=10.0).contains(&c.amperios()) {
                errs.push(format!(
                    "{}: el límite de corriente debe estar entre 0,01 y 10 A",
                    c.id
                ));
            }
            if c.tipo == Tipo::Capacitor && c.microfaradios() <= 0.0 {
                errs.push(format!("{}: la capacitancia debe ser mayor que 0", c.id));
            }
            if c.tipo == Tipo::Etiqueta && c.red().is_empty() {
                errs.push(format!(
                    "{}: la etiqueta necesita un nombre de red (campo \"nombre\").",
                    c.id
                ));
            }
            if c.tipo == Tipo::Dip {
                let filas: Vec<(u8, i32, u8)> = c
                    .pines
                    .iter()
                    .filter_map(|p| match Hole::parse(p) {
                        Some(Hole::Main { board, row, col }) => Some((row, col, board)),
                        _ => None,
                    })
                    .collect();
                let fila = |r: u8| filas.iter().filter(|x| x.0 == r).count();
                if filas.len() != 8 || fila(4) != 4 || fila(5) != 4 {
                    errs.push(format!(
                        "{}: el bloque DIP necesita 8 orificios principales: 4 en la fila e y 4 en la fila f.",
                        c.id
                    ));
                } else {
                    let board = filas[0].2;
                    let col = filas.iter().map(|x| x.1).min().unwrap_or(1);
                    let bien = filas.iter().all(|x| x.2 == board)
                        && (0..4).all(|k| filas[k].1 == col + k as i32)
                        && (0..4).all(|k| filas[4 + k].1 == col + k as i32);
                    if !bien {
                        errs.push(format!(
                            "{}: las patas del bloque DIP deben ser las mismas 4 columnas en la fila e y en la f, en la misma placa.",
                            c.id
                        ));
                    }
                    if col + 3 > self.columnas {
                        errs.push(format!(
                            "{}: el bloque DIP no cabe; muévelo a la columna {} o antes.",
                            c.id,
                            self.columnas - 3
                        ));
                    }
                }
            }
            match c.holes() {
                Err(e) => errs.push(e),
                Ok(hs) => {
                    let half = hs.len() as i32 / 2;
                    if c.tipo == Tipo::Chip && hs[0].col() + half - 1 > self.columnas {
                        errs.push(format!(
                            "{}: el chip no cabe en una placa de {} columnas; mueve el pin 1 a la columna {} o antes.",
                            c.id,
                            self.columnas,
                            self.columnas - (half - 1)
                        ));
                        continue;
                    }
                    for h in hs {
                        if h.board() > self.tableros {
                            errs.push(format!(
                                "El orificio {} está en la placa {}, pero el circuito solo tiene {} placa(s).",
                                h.name(),
                                h.board(),
                                self.tableros
                            ));
                        }
                        if h.col() > self.columnas {
                            errs.push(format!(
                                "El orificio {} está en la columna {}, pero la placa solo tiene {} columnas.",
                                h.name(),
                                h.col(),
                                self.columnas
                            ));
                        }
                        if let Some(o) = used.insert(h, c.id.clone()) {
                            errs.push(format!(
                                "El orificio {} ya está ocupado por {} (lo quiere usar {})",
                                h.name(),
                                o,
                                c.id
                            ));
                        }
                    }
                }
            }
        }
        errs
    }
    pub fn next_id(&self, prefix: &str) -> String {
        (1..)
            .map(|n| format!("{prefix}{n}"))
            .find(|id| self.find(id).is_none())
            .unwrap()
    }
    pub fn find(&self, id: &str) -> Option<&Comp> {
        self.componentes.iter().find(|c| c.id == id)
    }
    pub fn completar_ids(&mut self) {
        for i in 0..self.componentes.len() {
            if self.componentes[i].id.trim().is_empty() {
                self.componentes[i].id = self.next_id(self.componentes[i].tipo.prefix());
            }
        }
    }
}

pub const RES_VALS: &[f64] = &[
    100.0, 220.0, 330.0, 470.0, 1000.0, 2200.0, 4700.0, 10000.0, 47000.0, 100000.0,
];
pub const LED_COLORS: &[&str] = &["rojo", "verde", "amarillo", "azul", "blanco"];
pub const WIRE_COLORS: &[&str] = &[
    "rojo", "negro", "azul", "verde", "amarillo", "naranja", "blanco",
];
pub const VOLTS: &[f64] = &[3.3, 4.5, 5.0, 9.0, 12.0];
/// Capacitancias típicas en microfaradios.
pub const CAP_VALS: &[f64] = &[0.1, 1.0, 10.0, 100.0, 470.0, 1000.0, 4700.0];
/// Límites de corriente típicos de una fuente de laboratorio, en amperios.
pub const AMPS: &[f64] = &[0.1, 0.5, 1.0, 2.0, 3.0];

pub fn fmt_faradios(uf: f64) -> String {
    if uf >= 10.0 {
        format!("{:.0} µF", uf)
    } else {
        format!("{uf:.1} µF")
    }
}

pub fn fmt_ohm(v: f64) -> String {
    let t = |x: f64| {
        let s = format!("{:.1}", x);
        s.trim_end_matches(".0").replace('.', ",")
    };
    if v >= 1e6 {
        format!("{} MΩ", t(v / 1e6))
    } else if v >= 1e3 {
        format!("{} kΩ", t(v / 1e3))
    } else {
        format!("{} Ω", t(v))
    }
}

// ---------- archivos ----------

pub fn archivo_por_defecto() -> PathBuf {
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    home.join("CircuitosIA").join("circuito_actual.json")
}

pub fn cargar(path: &Path) -> Result<Circuito, String> {
    let s = std::fs::read_to_string(path)
        .map_err(|e| format!("No pude leer {}: {e}", path.display()))?;
    parse_text(&s)
}

pub fn guardar(path: &Path, c: &Circuito) -> Result<(), String> {
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_string_pretty(c).unwrap()).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, path).map_err(|e| e.to_string())
}

/// Acepta texto con el JSON dentro (por ejemplo la respuesta de un chat de IA con ```json).
pub fn parse_text(s: &str) -> Result<Circuito, String> {
    let a = s.find(['{', '[']);
    let b = s.rfind(['}', ']']);
    let body = match (a, b) {
        (Some(a), Some(b)) if b > a => &s[a..=b],
        _ => return Err("No encontré un circuito en formato JSON en el texto.".into()),
    };
    let mut c = match serde_json::from_str::<Circuito>(body) {
        Ok(c) => c,
        Err(e) => match serde_json::from_str::<Vec<Comp>>(body) {
            Ok(v) => Circuito {
                nombre: String::new(),
                componentes: v,
                ..Default::default()
            },
            Err(_) => return Err(format!("El JSON no es válido: {e}")),
        },
    };
    c.completar_ids();
    Ok(c)
}

// ---------- ejemplos ----------

const PRACTICA5_JSON: &str = include_str!("../assets/practica5.json");
const PRACTICA6_RUMBO_JSON: &str =
    include_str!("../assets/Practica 6 - Daniel Gibran Alvarez Armienta - rumbo.json");
const PRACTICA6_CELULAR_JSON: &str =
    include_str!("../assets/Practica 6 - Daniel Gibran Alvarez Armienta - celular.json");
const PRACTICA7_DECODER_JSON: &str =
    include_str!("../assets/Practica 7 - Daniel Gibran Alvarez Armienta - decodificador.json");
const PRACTICA7_SUMADOR_JSON: &str =
    include_str!("../assets/Practica 7 - Daniel Gibran Alvarez Armienta - sumador.json");
const PROYECTO_FINAL_JSON: &str = include_str!(
    "../assets/Proyecto Final - Daniel Gibran Alvarez Armienta y Jose Salvador Arreguin Verdugo.json"
);
const EJEMPLO_74151_JSON: &str = include_str!("../assets/ejemplo_74151.json");
const EJEMPLO_74157_JSON: &str = include_str!("../assets/ejemplo_74157.json");
const EJEMPLO_7485_JSON: &str = include_str!("../assets/ejemplo_7485.json");
const EJEMPLO_POT_JSON: &str = include_str!("../assets/ejemplo_potenciometro.json");
const EJEMPLO_PULSADOR_JSON: &str = include_str!("../assets/ejemplo_pulsador.json");
const EJEMPLO_ANALOGICO_JSON: &str = include_str!("../assets/ejemplo_analogico.json");

pub fn ejemplos() -> Vec<Circuito> {
    use Tipo::*;
    let k = Comp::nuevo;
    let mut v = vec![
        Circuito {
            nombre: "LED con resistencia".into(),
            componentes: vec![
                k("F1", Fuente, &["t+1", "t-1"]).v(5.0),
                k("W1", Cable, &["t+5", "a5"]).c("rojo"),
                k("R1", Resistencia, &["c5", "c9"]).v(330.0),
                k("D1", Led, &["d9", "d10"]).c("rojo"),
                k("W2", Cable, &["a10", "t-10"]).c("negro"),
            ],
            ..Default::default()
        },
        Circuito {
            nombre: "Compuerta AND con dos interruptores".into(),
            componentes: vec![
                k("F1", Fuente, &["t+1", "t-1"]).v(5.0),
                k("U1", Chip, &["f12"]).m("74HC08"),
                k("W1", Cable, &["t+29", "b+29"]).c("rojo"),
                k("W2", Cable, &["t-30", "b-30"]).c("negro"),
                k("W3", Cable, &["a12", "t+12"]).c("rojo"),
                k("W4", Cable, &["j18", "b-18"]).c("negro"),
                k("W5", Cable, &["b+3", "j3"]).c("rojo"),
                k("S1", Interruptor, &["h3", "h5"]).on(),
                k("R1", Resistencia, &["j5", "b-5"]).v(10000.0),
                k("W6", Cable, &["g5", "g12"]).c("amarillo"),
                k("W7", Cable, &["b+7", "j7"]).c("rojo"),
                k("S2", Interruptor, &["h7", "h9"]).on(),
                k("R2", Resistencia, &["j9", "b-9"]).v(10000.0),
                k("W8", Cable, &["g9", "g13"]).c("azul"),
                k("R3", Resistencia, &["h14", "h20"]).v(330.0),
                k("D1", Led, &["i20", "i21"]).c("verde"),
                k("W9", Cable, &["j21", "b-21"]).c("negro"),
            ],
            ..Default::default()
        },
        Circuito {
            nombre: "Inversor NOT con un interruptor".into(),
            componentes: vec![
                k("F1", Fuente, &["t+1", "t-1"]).v(5.0),
                k("W1", Cable, &["t+3", "b+3"]).c("rojo"),
                k("W2", Cable, &["t-2", "b-2"]).c("negro"),
                k("U1", Chip, &["f10"]).m("74HC04"),
                k("W3", Cable, &["a10", "t+10"]).c("rojo"),
                k("W4", Cable, &["j16", "b-16"]).c("negro"),
                k("W5", Cable, &["b+6", "j6"]).c("rojo"),
                k("S1", Interruptor, &["h6", "h8"]),
                k("R1", Resistencia, &["j8", "b-8"]).v(10000.0),
                k("W6", Cable, &["g8", "g10"]).c("amarillo"),
                k("R2", Resistencia, &["h11", "h20"]).v(330.0),
                k("D1", Led, &["i20", "i21"]).c("rojo"),
                k("W7", Cable, &["j21", "b-21"]).c("negro"),
            ],
            ..Default::default()
        },
    ];
    for json in [
        PRACTICA5_JSON,
        PRACTICA6_RUMBO_JSON,
        PRACTICA6_CELULAR_JSON,
        EJEMPLO_74151_JSON,
        EJEMPLO_74157_JSON,
        EJEMPLO_7485_JSON,
        EJEMPLO_POT_JSON,
        EJEMPLO_PULSADOR_JSON,
        EJEMPLO_ANALOGICO_JSON,
        PRACTICA7_DECODER_JSON,
        PRACTICA7_SUMADOR_JSON,
        PROYECTO_FINAL_JSON,
    ] {
        if let Ok(p) = serde_json::from_str::<Circuito>(json) {
            v.push(p);
        }
    }
    v.push(Circuito {
        nombre: "Capacitor de desacople en la fuente".into(),
        componentes: vec![
            k("F1", Fuente, &["t+1", "t-1"]).v(5.0),
            k("W1", Cable, &["t+5", "a5"]).c("rojo"),
            k("R1", Resistencia, &["c5", "c9"]).v(330.0),
            k("D1", Led, &["d9", "d10"]).c("rojo"),
            k("C1", Capacitor, &["t+20", "t-20"]).v(470.0),
            k("W2", Cable, &["a10", "t-10"]).c("negro"),
        ],
        ..Default::default()
    });
    v
}

// ---------- guía para agentes de IA ----------

pub fn guia() -> String {
    let chips: Vec<String> = CHIPS
        .iter()
        .map(|c| format!("  - {} ({}): {}", c.modelo, c.nombre, c.pinout()))
        .collect();
    let ejemplo = serde_json::to_string_pretty(&ejemplos()[0]).unwrap();
    format!(
        r#"GUÍA DEL FORMATO DE CIRCUITOS - OpenCircuit

Un circuito es un JSON:
{{"nombre": "...", "columnas": 30, "tableros": 1, "componentes": [ ... ]}}
- "columnas": columnas por placa, de 8 a 60 (por defecto 30).
- "tableros": 1 a 3 placas en fila (por defecto 1).
- "carpetas": lista opcional de carpetas vacías; las piezas se agrupan con "carpeta".

LA PROTOBOARD
- Orificios principales: letra de fila + número de columna: "a1", "e12", "j60".
  Filas a-e = mitad superior, f-j = mitad inferior. Los 5 orificios de una columna
  en a-e están conectados entre sí; igual los de f-j. Las dos mitades NO se tocan
  (canal central).
- Para la segunda y tercera placa añade @2 o @3: "a1@2", "t+5@3".
  Sin sufijo se entiende la placa 1.
- Rieles de alimentación (todos sus orificios conectados a lo largo):
  "t+N" riel superior positivo, "t-N" riel superior negativo,
  "b+N" riel inferior positivo, "b-N" riel inferior negativo (N = 1..columnas).
  Los rieles superior e inferior NO están unidos: únelos con cables si hace falta.
- En cada orificio cabe UNA sola pata o punta de cable.
- Las placas NO están unidas por dentro: lleva +5 V y GND de una a otra con cables
  entre sus rieles.

COMPONENTES (campos: id, tipo, pines y, según el tipo, valor / amperios / color / modelo /
nombre / cerrado / presionado / posicion / carpeta)
- {{"id":"F1","tipo":"fuente","valor":5,"amperios":1,"pines":["t+1","t-1"]}}
    pines = [+, -]; valor = voltios (0,5 a 24; 5 por defecto); amperios = límite de
    corriente de la fuente (0,01 a 10 A; 1 por defecto). Si la carga pide más, la app avisa.
- {{"id":"R1","tipo":"resistencia","valor":330,"pines":["c5","c9"]}}   valor = ohmios (1 a 10 M).
- {{"id":"C1","tipo":"capacitor","valor":100,"pines":["c5","c9"]}}
    valor = microfaradios. En corriente continua (estado estable) es circuito abierto:
    la app muestra el voltaje entre sus terminales, no simula la carga transitoria.
    Respeta la polaridad si es electrolítico.
- {{"id":"D1","tipo":"led","color":"rojo","pines":["d9","d10"]}}
    pines = [ánodo (+, pata larga), cátodo (-)]. Colores: {leds}.
    Pon siempre una resistencia en serie (220 a 1000 ohmios).
- {{"id":"S1","tipo":"interruptor","cerrado":false,"pines":["h3","h5"]}}
    Interruptor suelto de 2 patas (piezas antiguas).
- {{"id":"SW1","tipo":"dip","posiciones":[true,false,false,false],"pines":["e5","e6","e7","e8","f5","f6","f7","f8"]}}
    Bloque DIP de 4 interruptores, como el de las prácticas: cruza el canal central.
    pines = las 4 patas de la fila e y luego las 4 de la fila f, en las mismas columnas.
    posiciones = estado ON/OFF de cada interruptor (1 a 4, de izquierda a derecha).
    Cada posición cerrada une eN con fN; así una entrada sube a la mitad de arriba.
- {{"id":"P1","tipo":"potenciometro","valor":10000,"posicion":0.5,"pines":["a5","a6","a7"]}}
    pines = [extremo A, cursor, extremo B]. posicion va de 0 a 1.
- {{"id":"B1","tipo":"pulsador","presionado":false,"pines":["h3","h5"]}}
    Pulsador momentáneo: se cierra solo mientras se mantiene presionado.
- {{"id":"W1","tipo":"cable","color":"rojo","pines":["t+5","a5"]}}   colores: {wires}.
    "carpeta" es opcional: agrupa la pieza, por ejemplo "Cables/rojo". Las subcarpetas
    se separan con "/". La app las muestra en la pestaña Grupos (enfocar, ocultar, ordenar).
- {{"id":"U1","tipo":"chip","modelo":"74HC08","pines":["f12"]}}
    pines = [orificio del pin 1]. El chip queda sobre el canal central con la muesca
    a la izquierda. En DIP-14: pines 1-7 en la fila f, columnas N..N+6; pines 14-8
    en la fila e, columnas N..N+6. En DIP-16: pines 1-8 en f, columnas N..N+7;
    pines 16-9 en e, columnas N..N+7. N máximo: 54 en DIP-14 y 53 en DIP-16.
    VCC y GND son los pines que indique el modelo (14/7 en DIP-14; 16/8 en la
    mayoría de DIP-16; el 7483 usa 5/12): ambos deben ir a la fuente.
    Se aceptan 74HC08/7408/74LS08, 74HC32/7432/74LS32 y 74HC04/7404/74LS04
    (mismo patillaje y misma función a 5 V).
  Modelos:
{chips}
- {{"id":"DS1","tipo":"display","pines":["c20"]}}
    Display de 7 segmentos de 1.2 pulgadas, cátodo común, 10 pines como el módulo real.
    pines = [orificio del pin g, arriba a la izquierda]. La fila de arriba es g, f, común,
    a, b en las columnas N..N+4; la de abajo es e, d, común, c, dp cuatro filas más abajo.
    Los dos comunes van a GND (están unidos por dentro). Cada segmento necesita su
    resistencia (470 ohmios) entre el pin del segmento y la salida que lo controla.
    El punto decimal (dp) puede quedar sin conectar.
    Tambien se acepta el modelo antiguo de 8 pines en una fila: a, b, c, d, e, f, g, común.
- {{"id":"L1","tipo":"etiqueta","nombre":"p1","pines":["g12"]}}
    Etiqueta de red: una sola pata. Dos etiquetas con el MISMO nombre quedan conectadas
    aunque estén en placas distintas. Úsalas para las redes lógicas y para GND.

ETIQUETAS (la forma cómoda de conectar chips en varias placas)
- Pon una etiqueta en la misma columna que el pin, pero en la fila de al lado:
  pin en fN -> etiqueta en gN; pin en eN -> etiqueta en dN. Así la etiqueta toca
  el mismo grupo de 5 orificios que el pin.
- Repite el mismo nombre en todos los pines de esa red (salida y entradas).
- Para una entrada que no se usa, pon una etiqueta "GND" en su fila adyacente.
- Para unir la red GND al negativo, pon una etiqueta "GND" en un orificio del riel b-.

REGLAS PARA QUE FUNCIONE
- Ids únicos: F, R, C, D, S, SW, W, U, DS, L seguidos de un número.
- Conecta la fuente a los rieles y lleva + y - con cables a donde haga falta.
- Una entrada de chip con un interruptor necesita una resistencia de 10000 ohmios
  hacia el - (pull-down) para no quedar "al aire" cuando el interruptor está abierto.
- No unas nunca + y - directamente (cortocircuito).
- Un display de cátodo común lleva el común a GND y una resistencia por segmento.
  Si tu display tiene dos pines de común, conecta los dos a GND.

EJEMPLO
{ejemplo}
"#,
        leds = LED_COLORS.join(", "),
        wires = WIRE_COLORS.join(", "),
        chips = chips.join("\n"),
    )
}
