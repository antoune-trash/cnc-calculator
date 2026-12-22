use rust_decimal::Decimal as D;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub type Fields = BTreeMap<String, String>;
#[derive(Clone, Serialize, Deserialize, Debug, PartialEq, Default)]
#[serde(deny_unknown_fields)]
pub struct Preset {
    pub name: String,
    #[serde(rename = "markup_multiplier")]
    pub value: String,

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
    ("depth_prices", "Ставки по глубине", "База, ₽/м контура"),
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
    let mut names = BTreeSet::new();
    for row in rows {
        let v = number(&row.value, GROUPS[group].2)?;
        let name = if group == 7 {
            let material = row.name.trim().to_lowercase();
            let limit = number(&row.depth, "Глубина до, мм")?;
            if material.is_empty() || limit.is_zero() || v.is_zero() {
                return Err("Укажите материал, положительную глубину и цену реза".into());
            }
            format!("{material}:{}", limit.normalize())
        } else if group >= 5 {
            number(&row.name, "Порог")?.normalize().to_string()
        } else {
            row.name.trim().to_lowercase()
        };
        if name.is_empty() || !names.insert(name) {
            return Err("Укажите уникальные названия или пороги".into());
        }
        if (group == 0 && v.is_zero())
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
#[serde(deny_unknown_fields)]
pub struct Order {
    pub use_global: bool,
    pub fields: Fields,
    pub tools: Vec<Fields>,
    pub tiers: [Rows; 2],
    pub cut_prices: Rows,
    pub customer_material: bool,
    pub whole_sheet: bool,

    pub partial_cut: bool,
    pub by_length: bool,
}

impl Order {
    pub fn tool_changes(&self) -> usize {
        if self.by_length {
            0
        } else {
            self.tools.len().saturating_sub(1)
        }
    }

    pub fn blank(tiers: [Rows; 2], cut_prices: Rows) -> Self {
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
            ("meter_price", ""),
            ("life", "12"),
            ("length", ""),
            ("cut_depth", ""),
            ("rate", "900"),
            ("setup_minutes", "0"),
            ("setup_rate", "500"),
            ("prep_minutes", "0"),
            ("prep_rate", "500"),
            ("tool_change", "20"),
            ("finish_minutes", "0"),
            ("finish_rate", "500"),
            ("markup", "30"),
            ("tax", "0"),
            ("min", "500"),
        ]
        .into_iter()
        .map(|(k, v)| (k.into(), v.into()))
        .collect();
        Self {
            use_global: true,
            fields,
            tools: vec![],
            tiers,
            cut_prices,
            customer_material: false,
            whole_sheet: false,
            partial_cut: false,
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

pub const PARAMS: [(&str, &str, Option<(usize, &str)>); 8] = [
    ("rate", "Машино-час, ₽/ч", Some((2, "₽/ч"))),
    ("setup_rate", "Наладка станка, ₽/ч", None),
    ("prep_rate", "Подготовка УП в CAM, ₽/ч", None),
    ("finish_rate", "Постобработка, ₽/ч", None),
    ("tool_change", "Смена фрезы, ₽", None),
    ("markup", "Наценка на работу, %", Some((3, "%"))),
    ("tax", "Налог, %", Some((4, "%"))),
    ("min", "Минимум заказа, ₽", None),
];

pub fn calculator_defaults() -> Fields {
    let order = Order::blank(Default::default(), vec![]);
    PARAMS
        .iter()
        .map(|&(key, _, _)| (key.to_owned(), order.fields[key].clone()))
        .collect()
}
