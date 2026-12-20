use rust_decimal::Decimal as D;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub type Fields = BTreeMap<String, String>;
#[derive(Clone, Serialize, Deserialize, Debug, PartialEq, Default)]
pub struct Preset {
    pub name: String,
    #[serde(rename = "markup_multiplier")]
    pub value: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub cut_rate: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub depth: String,
}
pub type Rows = Vec<Preset>;
pub const GROUPS: [(&str, &str, &str); 8] = [
    ("stock", "Материалы", "Ресурс фрезы, ч"),
    ("cutters", "Фрезы", "Цена, ₽"),
    ("machines", "Станки", "Ставка, ₽/ч"),
    ("markup", "Наценки", "Наценка, %"),
    ("tax", "Налоги", "С выручки, %"),
    ("tiers", "По времени", "К наценке, ×"),
    ("cut_tiers", "По метражу", "К наценке, ×"),
    ("plywood", "Раскрой фанеры", "База, ₽/м контура"),
];

pub fn number(raw: &str, label: &str) -> Result<D, String> {
    let s = raw.trim().replace(',', ".");
    let bad = || format!("Проверьте поле «{label}»");
    if s.is_empty()
        || !s.bytes().all(|c| c.is_ascii_digit() || c == b'.')
        || s.split_once('.').is_some_and(|(_, r)| r.len() > 6)
    {
        return Err(bad());
    }
    let n = D::from_str_exact(&s).map_err(|_| bad())?;
    if n > D::from(1_000_000_000) {
        return Err(bad());
    }
    Ok(n)
}
pub(crate) fn count(s: &str) -> Result<u32, String> {
    s.trim()
        .parse::<u32>()
        .ok()
        .filter(|n| (1..=1_000_000).contains(n))
        .ok_or_else(|| "Тираж — целое число от 1 до 1 000 000".into())
}
pub fn validate(group: usize, rows: &Rows) -> Result<(), String> {
    if group == 7 && rows.is_empty() {
        return Err("Добавьте тариф фанеры".into());
    }
    let mut names = BTreeSet::new();
    for row in rows {
        let v = number(&row.value, GROUPS[group].2)?;
        if group == 0 {
            for (raw, label) in [
                (&row.cut_rate, "Цена реза"),
                (&row.depth, "Глубина прохода"),
            ] {
                if !raw.is_empty() && number(raw, label)?.is_zero() {
                    return Err(format!("{label} должна быть больше нуля"));
                }
            }
        }
        let name = if group >= 5 {
            number(&row.name, "Порог")?.normalize().to_string()
        } else {
            row.name.trim().to_lowercase()
        };
        if name.is_empty() || !names.insert(name) {
            return Err("Укажите уникальные названия или пороги".into());
        }
        if (group == 7 && (v.is_zero() || number(&row.name, "Толщина")?.is_zero()))
            || (group == 0 && v.is_zero())
            || (group == 4 && v >= D::from(100))
            || (matches!(group, 5 | 6) && v > D::from(100))
            || (group == 3 && v > D::from(10000))
        {
            return Err(format!(
                "Недопустимое значение в разделе «{}»",
                GROUPS[group].1
            ));
        }
    }
    if matches!(group, 5 | 6) && !names.contains("0") {
        return Err("Добавьте порог от нуля.".into());
    }
    Ok(())
}

#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
pub struct Order {
    pub fields: Fields,
    pub tools: Vec<Fields>,
    pub tiers: [Rows; 2],
    pub plywood: Rows,
    pub customer_material: bool,
    pub whole_sheet: bool,

    pub by_length: bool,
}

impl Order {
    pub fn blank(tiers: [Rows; 2], plywood: Rows) -> Self {
        let fields = [
            ("title", ""),
            ("qty", "1"),
            ("sx", "1500"),
            ("sy", "1500"),
            ("sz", "5"),
            ("price", "0"),
            ("x", ""),
            ("y", ""),
            ("material", "Фанера"),
            ("speed", "2"),
            ("tool_price", "900"),
            ("life", "12"),
            ("length", ""),
            ("cut_rate", ""),
            ("depth", ""),
            ("rate", "900"),
            ("prep", "0"),
            ("finish", "0"),
            ("markup", "30"),
            ("tax", "0"),
            ("min", "1000"),
        ]
        .into_iter()
        .map(|(k, v)| (k.into(), v.into()))
        .collect();
        Self {
            fields,
            tools: vec![],
            tiers,
            plywood,
            customer_material: false,
            whole_sheet: false,
            by_length: false,
        }
    }

    pub fn title(&self) -> String {
        self.fields
            .get("title")
            .filter(|s| !s.trim().is_empty())
            .cloned()
            .unwrap_or_else(|| "Без названия".into())
    }
}

pub fn is_plywood(name: &str) -> bool {
    name.trim().to_lowercase() == "фанера"
}
