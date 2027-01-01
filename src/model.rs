use rust_decimal::Decimal as D;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub fn name_key(name: &str) -> String {
    name.trim().to_lowercase()
}

pub type Fields = BTreeMap<String, String>;
mod hourly;
pub use hourly::*;
#[derive(Clone, Serialize, Deserialize, Debug, PartialEq, Default)]
#[serde(deny_unknown_fields)]
pub struct Preset {
    pub name: String,
    #[serde(rename = "markup_multiplier")]
    pub value: String,

    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub depth: String,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub machine: Fields,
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
pub const MACHINES: usize = 2;
pub const MACHINE_FIELDS: &[(&str, &str)] = &[
    ("power_kw", "Мощность шпинделя, кВт"),
    ("min_rpm", "Мин. обороты, об/мин"),
    ("max_rpm", "Макс. обороты, об/мин"),
    ("rigidity", "Коэффициент жёсткости"),
    ("travel_x", "Ход X, мм"),
    ("travel_y", "Ход Y, мм"),
    ("travel_z", "Ход Z, мм"),
    ("feed_x", "Подача X"),
    ("feed_y", "Подача Y"),
    ("feed_z", "Подача Z"),
    ("rapid_x", "Быстрый ход X"),
    ("rapid_y", "Быстрый ход Y"),
    ("rapid_z", "Быстрый ход Z"),
    ("change_sec", "Время смены, с"),
    ("change_type", "Тип смены"),
];

fn validate_machine(fields: &Fields) -> Result<(), String> {
    for (key, value) in fields {
        if let Some(&(_, title)) = COST_FIELDS.iter().find(|f| f.0 == key) {
            check_cost_field(key, value, title)?;
            continue;
        }
        let title = MACHINE_FIELDS
            .iter()
            .find(|f| f.0 == key)
            .ok_or_else(|| format!("Неизвестный параметр {key}"))?
            .1;
        if key == "change_type" {
            if !matches!(value.as_str(), "manual" | "auto") {
                return Err(title.into());
            }
        } else if number(value, title)?.is_zero()
            && !matches!(key.as_str(), "min_rpm" | "change_sec" | "rigidity")
        {
            return Err(format!("«{title}» должно быть больше нуля"));
        }
    }
    if let (Some(min), Some(max)) = (fields.get("min_rpm"), fields.get("max_rpm")) {
        if number(min, "Мин. обороты")? > number(max, "Макс. обороты")? {
            return Err("Минимальные обороты выше максимальных".into());
        }
    }
    Ok(())
}

pub fn validate(group: usize, rows: &Rows) -> Result<(), String> {
    let mut names = BTreeSet::new();
    for row in rows {
        if group == MACHINES {
            validate_machine(&row.machine).map_err(|e| format!("{} · {e}", row.name))?;
        } else if !row.machine.is_empty() {
            return Err("Параметры станка вне справочника станков".into());
        }
        let v =
            if group == MACHINES && row.value.is_empty() && row.machine.contains_key("rate_mode") {
                hour_cost(&row.machine)
                    .map_err(|e| format!("{} · {e}", row.name))?
                    .total
            } else {
                number(&row.value, GROUPS[group].2)?
            };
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
    pub fn catalog_rates(tables: &[Rows]) -> ([Rows; 2], Rows) {
        ([tables[5].clone(), tables[6].clone()], tables[7].clone())
    }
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
