// Only typed filters reach SQL. Perceptual coordinates use thousandths of OKLab.
use super::{
    parser::{Column, Expr, Filter},
    plan::Plan,
};
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Colors {
    colors: Vec<u32>,
    radius: i32,
    dominant: bool,
}
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Feature {
    Dimensions(u32, u32),
    Ratio(u32, u32),
    Camera(String),
    Landscape,
    Portrait,
    Square,
    Animated(bool),
    Transparent(bool),
    Grayscale(bool),
    Dark(bool),
}

pub(super) fn pair(value: &str, sep: char) -> Result<(u32, u32), String> {
    let bad = "Use two positive numbers, e.g. 1920x1080 or 16:9";
    let (x, y) = value.split_once(sep).ok_or(bad)?;
    let n = |v: &str| {
        v.parse::<u32>()
            .ok()
            .filter(|i| (1..=1_000_000).contains(i))
            .ok_or(bad)
    };
    Ok((n(x)?, n(y)?))
}
pub(super) fn parse(key: &str, value: &str) -> Result<Filter, String> {
    use Feature::*;
    let boolean = || value.parse::<bool>().map_err(|_| "Use true or false");
    Ok(Filter::Feature(match key {
        "color" | "dominant" => {
            let (list, radius) = if let Some((v, t)) = value.split_once('~') {
                (
                    v,
                    t.parse::<i32>()
                        .ok()
                        .filter(|n| (0..=30).contains(n))
                        .ok_or("Color tolerance must be 0 to 30")?
                        * 10,
                )
            } else {
                (value, 120)
            };
            let mut colors = Vec::new();
            for name in list.split(',') {
                if colors.len() >= 8 {
                    return Err("Choose up to eight colors".into());
                }
                let rgb = match name {
                    "red" => 0xff0000,
                    "orange" => 0xff8800,
                    "yellow" => 0xffff00,
                    "green" => {
                        colors.push(0x008000);
                        0x00ff00
                    }
                    "teal" => 0x008080,
                    "cyan" | "aqua" => 0x00ffff,
                    "blue" => 0x0000ff,
                    "navy" => 0x000080,
                    "purple" => 0x800080,
                    "violet" => 0x8000ff,
                    "pink" => 0xffa0c0,
                    "magenta" => 0xff00ff,
                    "brown" => 0x8b4513,
                    "black" => 0,
                    "gray" | "grey" => 0x808080,
                    "white" => 0xffffff,
                    _ => name
                        .strip_prefix('#')
                        .filter(|s| s.len() == 6 && s.bytes().all(|c| c.is_ascii_hexdigit()))
                        .and_then(|hex| u32::from_str_radix(hex, 16).ok())
                        .ok_or("Use a common color name or #RRGGBB")?,
                };
                colors.push(rgb)
            }
            return Ok(Filter::Colors(Colors {
                colors,
                radius,
                dominant: key == "dominant",
            }));
        }
        "dimensions" => {
            let (w, h) = pair(value, 'x')?;
            Dimensions(w, h)
        }
        "ratio" => {
            let (w, h) = pair(value, ':')?;
            Ratio(w, h)
        }
        "camera" => Camera(value.into()),
        "orientation" => match value {
            "landscape" => Landscape,
            "portrait" => Portrait,
            "square" => Square,
            _ => return Err("Choose landscape, portrait or square".into()),
        },
        "animated" => Animated(boolean()?),
        "transparent" => Transparent(boolean()?),
        "grayscale" => Grayscale(boolean()?),
        "brightness" => Dark(match value {
            "light" => false,
            "dark" => true,
            _ => return Err("Choose light or dark".into()),
        }),
        _ => {
            return Err(
                "Unknown field. Use search help or quote literal text containing a colon".into(),
            );
        }
    }))
}
impl Expr {
    pub(super) fn has_color(&self) -> bool {
        match self {
            Expr::Meta(Filter::Colors(_)) => true,
            Expr::And(v) | Expr::Or(v) => v.iter().any(Self::has_color),
            Expr::Not(x) => x.has_color(),
            _ => false,
        }
    }
}

impl Plan {
    pub(super) fn image_condition(&mut self, condition: &str) -> String {
        if self.by_file {
            format!("EXISTS(SELECT 1 FROM images WHERE file=files.id AND {condition})")
        } else {
            format!("files.id IN (SELECT file FROM images WHERE {condition})")
        }
    }
    pub(super) fn feature(&mut self, f: &Feature) -> String {
        use Feature::*;
        let condition = match f {
            Dimensions(w, h) => format!("width={} AND height={}", self.bind(*w), self.bind(*h)),
            Ratio(w, h) => format!("width*{}=height*{}", self.bind(*h), self.bind(*w)),
            Landscape => "width>height".into(),
            Portrait => "height>width".into(),
            Square => "height=width".into(),
            Camera(s) => format!(
                "instr(lower(coalesce(make,'')||' '||coalesce(model,'')),{})>0",
                self.bind(s.clone())
            ),
            Animated(b) => format!("animated={}", self.bind(*b)),
            Transparent(b) => format!("transparent={}", self.bind(*b)),
            Grayscale(b) => format!("grayscale={}", self.bind(*b)),
            Dark(b) => if *b {
                "brightness<50"
            } else {
                "brightness>=50"
            }
            .into(),
        };
        self.image_condition(&condition)
    }

    // The same integer sphere defines the indexed candidates and the score.
    // Cover all intersecting a/b buckets, then constrain L before exact tests.
    pub(super) fn color_rows(&mut self, c: &Colors, point: bool) -> String {
        let mut parts = Vec::new();
        for rgb in &c.colors {
            let [l, a, b] = crate::images::lab(*rgb);
            let r = c.radius;
            let bins = |x: i32| ((x + 512 - r) / 64)..=((x + 512 + r) / 64);
            let buckets = bins(a)
                .flat_map(|i| bins(b).map(move |j| (i * 32 + j).to_string()))
                .collect::<Vec<_>>()
                .join(",");
            let lo = self.bind(l - r);
            let hi = self.bind(l + r);
            let axes = [("l", l), ("a", a), ("b", b)].map(|(k, n)| {
                let v = self.bind(n);
                format!("({k}-{v})*({k}-{v})")
            });
            let d = axes.join("+");
            let max = self.bind(r * r);
            let source = if point {
                "WHERE file=files.id AND"
            } else {
                "INDEXED BY gamut WHERE"
            };
            let slot = if c.dominant { "AND slot=0" } else { "" };
            let exact = if r == 0 {
                format!("AND rgb={}", self.bind(*rgb))
            } else {
                String::new()
            };
            parts.push(format!("SELECT file,1.0+weight/5000.0+8.0*({max}-({d}))/max(1,{max}) AS quality
                FROM swatches {source} bucket IN ({buckets}) AND l BETWEEN {lo} AND {hi} {slot} {exact} AND ({d})<={max}"));
        }
        parts.join(" UNION ALL ")
    }
    pub(super) fn color_set(&mut self, c: &Colors) -> String {
        if self.by_file {
            return format!("EXISTS({})", self.color_rows(c, true));
        }
        let rows = self.color_rows(c, false);
        format!("files.id IN (SELECT file FROM ({rows}))")
    }
    pub(super) fn quality(&mut self, c: &Colors) -> String {
        let rows = self.color_rows(c, true);
        format!("coalesce((SELECT max(quality) FROM ({rows})),0)")
    }
}
impl Column {
    pub(super) fn is_image(self) -> bool {
        matches!(self, Column::Width | Column::Height | Column::Taken)
    }
}
