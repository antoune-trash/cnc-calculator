use crate::model::*;
use rust_decimal::{Decimal as D, prelude::ToPrimitive};
use std::collections::BTreeMap;

const OVERFLOW: &str = "Слишком большие значения для расчёта";

struct BatchCosts {
    fixed: D,
    material: D,
    whole_sheet: bool,
    tariff_extra: D,
    variable: D,
    tax: D,
    markup: D,
    minimum: D,
}

impl BatchCosts {
    fn quote(
        &self,
        qty: u32,
        base: D,
        mult: D,
        minutes: D,
        area: D,
        sheet: D,
    ) -> Result<Quote, String> {
        let Self {
            fixed,
            material,
            whole_sheet,
            tariff_extra,
            variable,
            tax,
            markup,
            minimum,
        } = *self;
        let count = D::from(qty);
        let material_cost = if whole_sheet {
            material
        } else {
            material * count / base
        };
        let service_cost = variable.checked_mul(count).ok_or(OVERFLOW)? / base + fixed;
        let cost = service_cost + material_cost;
        if cost > D::from(1_000_000_000_000_000i64) {
            return Err(OVERFLOW.into());
        }
        // Тариф влияет на цену, но не увеличивает себестоимость и не скрывает прибыль.
        let price = |amount: D| {
            amount * D::from(100) / (D::from(100) - tax) * (D::ONE + markup * mult / D::from(100))
        };
        let service = price(service_cost + tariff_extra * count / base);
        let raw = price(material_cost) + service.max(minimum);
        let unit = (raw / count).ceil();
        let total = unit * count;

        Ok(Quote {
            qty,
            mult,
            unit,
            total,
            cost,
            profit: total * (D::ONE - tax / D::from(100)) - cost,
            minutes: minutes * count / base,
            percent: area * count * D::from(100) / (sheet * base),
            minimum: service < minimum,
        })
    }
}

// Переводим пороги в целые тиражи один раз. Несколько порогов могут
// приходиться на одну деталь, поэтому обрабатываем их по возрастанию.
fn quantities(rows: &Rows, qty: u32, capacity: D, work: D) -> Result<BTreeMap<u32, D>, String> {
    let cap = capacity.min(D::from(1_000_000)).to_u32().ok_or(OVERFLOW)?;
    let mut thresholds = BTreeMap::new();
    for row in rows {
        thresholds.insert(
            number(&row.name, "Порог")?,
            number(&row.value, "Коэффициент")?,
        );
    }
    let mut steps = BTreeMap::new();
    for (threshold, mult) in thresholds {
        // Деление выполняется последним, чтобы не округлять работу на одну деталь.
        let first = (threshold * D::from(qty))
            .checked_div(work)
            .ok_or(OVERFLOW)?
            .ceil()
            .max(D::ONE);
        if first <= D::from(cap) {
            steps.insert(first.to_u32().ok_or(OVERFLOW)?, mult);
        }
    }
    for size in [qty, cap] {
        let mult = *steps
            .range(..=size)
            .next_back()
            .ok_or("Добавьте порог от нуля")?
            .1;
        steps.insert(size, mult);
    }
    Ok(steps)
}

impl Order {
    fn read(&self, key: &str, label: &str) -> Result<D, String> {
        number(
            self.fields.get(key).map(String::as_str).unwrap_or(""),
            label,
        )
    }

    fn positive(&self, key: &str, label: &str) -> Result<D, String> {
        let value = self.read(key, label)?;
        if value.is_zero() {
            return Err(format!("Укажите {label}"));
        }
        Ok(value)
    }

    fn tool_costs(&self) -> Result<(D, D, D), String> {
        let life = self.positive("life", "ресурс фрезы")?;
        let mut wear = D::ZERO;
        let mut minutes = D::ZERO;
        for (i, t) in self.tools.iter().enumerate() {
            let get = |k: &str| {
                number(
                    t.get(k).map(String::as_str).unwrap_or(""),
                    &format!("Фреза №{}", i + 1),
                )
            };
            let time = get("minutes")?;
            if time.is_zero() || t.get("name").is_none_or(|s| s.trim().is_empty()) {
                return Err(format!("Укажите название и время фрезы №{}", i + 1));
            }
            minutes += time;
            wear += get("price")? * time / (life * D::from(60));
        }

        if minutes.is_zero() {
            return Err("Добавьте фрезу и укажите время её работы".into());
        }
        let machine = minutes * self.read("rate", "Ставка")? / D::from(60);
        Ok((minutes, machine, wear))
    }

    fn cut_cost(&self, thickness: D) -> Result<Cut, String> {
        let length = self.positive("length", "длину реза на партию")?;
        let depth = self.positive("depth", "глубину прохода")?;
        let passes = (thickness / depth).ceil();
        let path = length * passes;
        let (cost, tariff, estimated_minutes) = if is_plywood(&self.fields["material"]) {
            validate(7, &self.plywood)?;
            let mut rates = BTreeMap::new();
            for row in &self.plywood {
                rates.insert(number(&row.name, "Толщина")?, number(&row.value, "Тариф")?);
            }
            let rate=*rates.range(thickness..).next().ok_or("Добавьте толщину в справочнике «Раскрой фанеры» или выберите расчёт по времени")?.1;
            let minutes = path
                .checked_div(self.positive("speed", "среднюю скорость")?)
                .ok_or(OVERFLOW)?;
            let hourly = self.read("rate", "Станок")?
                + self.read("tool_price", "Цена фрезы")? / self.positive("life", "ресурс фрезы")?;
            let cost = minutes.checked_mul(hourly).ok_or(OVERFLOW)? / D::from(60);
            (cost, Some(rate), Some(minutes))
        } else {
            let rate = self.positive("cut_rate", "цену реза за метр одного прохода")?;
            (path.checked_mul(rate).ok_or(OVERFLOW)?, None, None)
        };
        if cost > D::from(1_000_000_000_000_000i64) {
            return Err(OVERFLOW.into());
        }
        Ok(Cut {
            length,
            passes,
            cost,
            tariff,
            estimated_minutes,
        })
    }

    pub fn calculate(&self) -> Result<Report, String> {
        let f = &self.fields;
        let qty = count(f.get("qty").map(String::as_str).unwrap_or(""))?;
        let n = D::from(qty);
        if f.get("material").is_none_or(|s| s.trim().is_empty()) {
            return Err("Укажите материал".into());
        }
        let sx = self.positive("sx", "длину листа")?;
        let sy = self.positive("sy", "ширину листа")?;
        let thickness = self.positive("sz", "толщину листа")?;
        let x = if self.whole_sheet {
            sx
        } else {
            self.positive("x", "длину куска на партию")?
        };
        let y = if self.whole_sheet {
            sy
        } else {
            self.positive("y", "ширину куска на партию")?
        };
        if !(x <= sx && y <= sy || x <= sy && y <= sx) {
            return Err("Кусок не помещается на лист".into());
        }
        let area = x * y;
        let sheet = sx * sy;

        let capacity = (sheet * n).checked_div(area).ok_or(OVERFLOW)?.floor();
        let (minutes, machine, wear, cut) = if self.by_length {
            (D::ZERO, D::ZERO, D::ZERO, Some(self.cut_cost(thickness)?))
        } else {
            let (minutes, machine, wear) = self.tool_costs()?;
            (minutes, machine, wear, None)
        };
        let tax = self.read("tax", "Налог")?;
        let markup = self.read("markup", "Наценка")?;
        if tax >= D::from(100) || markup > D::from(10000) {
            return Err("Проверьте проценты. Налог должен быть меньше 100%".into());
        }
        let material = area
            .checked_mul(self.read("price", "Цена листа")?)
            .ok_or(OVERFLOW)?
            / sheet;
        let prep = self.read("prep", "Подготовка")?;
        let finish = self.read("finish", "Постобработка")?;
        let minimum = self.read("min", "Минимум")?;
        let charged_material = if self.customer_material {
            D::ZERO
        } else {
            material
        };
        let variable = machine + wear + cut.as_ref().map_or(D::ZERO, |c| c.cost) + finish * n;
        if variable.is_zero() && prep.is_zero() && charged_material.is_zero() {
            return Err("Укажите стоимость работ или материала".into());
        }
        let tariff_extra = cut
            .as_ref()
            .and_then(|c| c.tariff.map(|rate| (rate * c.length - c.cost).max(D::ZERO)))
            .unwrap_or_default();
        let costs = BatchCosts {
            fixed: prep,
            variable,
            material: charged_material,
            whole_sheet: self.whole_sheet,
            tariff_extra,
            markup,
            tax,
            minimum,
        };
        let mode = usize::from(self.by_length);
        let work = cut.as_ref().map_or(minutes, |c| c.length * c.passes);
        validate(5 + mode, &self.tiers[mode])?;

        let quotes = quantities(&self.tiers[mode], qty, capacity, work)?
            .into_iter()
            .map(|(size, mult)| costs.quote(size, n, mult, minutes, area, sheet))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Report {
            qty,
            quotes,
            cut,
            material,
            machine,
            wear,
            prep,
            finish: finish * n,
            tax,
            capacity,
        })
    }
}

#[derive(Debug)]
pub struct Quote {
    pub qty: u32,
    pub mult: D,
    pub unit: D,
    pub total: D,
    pub cost: D,
    pub profit: D,
    pub minutes: D,
    pub percent: D,
    pub minimum: bool,
}

#[derive(Debug)]
pub struct Cut {
    pub length: D,
    pub passes: D,
    pub tariff: Option<D>,
    pub estimated_minutes: Option<D>,
    pub cost: D,
}

#[derive(Debug)]
pub struct Report {
    pub cut: Option<Cut>,
    pub qty: u32,
    pub quotes: Vec<Quote>,
    pub material: D,
    pub machine: D,
    pub wear: D,
    pub prep: D,
    pub finish: D,
    pub tax: D,
    pub capacity: D,
}

impl Report {
    pub fn current(&self) -> &Quote {
        self.quotes.iter().find(|q| q.qty == self.qty).unwrap()
    }
}
