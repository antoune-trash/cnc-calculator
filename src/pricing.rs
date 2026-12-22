use crate::model::*;
use rust_decimal::{Decimal as D, prelude::ToPrimitive};
use std::collections::BTreeMap;

const OVERFLOW: &str = "Слишком большие значения для расчёта";

struct BatchCosts {
    fixed: D,
    material: D,
    whole_sheet: bool,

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
        let price = |amount: D| {
            amount * D::from(100) / (D::from(100) - tax) * (D::ONE + markup * mult / D::from(100))
        };
        let service = price(service_cost);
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

    fn tool_costs(&self) -> Result<(D, D, Vec<ToolWear>), String> {
        let life = self.positive("life", "ресурс фрезы")?;
        let mut wear = Vec::new();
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
            let price = get("price")?;
            let resource = life * D::from(60);
            wear.push(ToolWear {
                minutes: time,
                percent: time * D::from(100) / resource,
                cost: price * time / resource,
            });
        }

        if minutes.is_zero() {
            return Err("Добавьте фрезу и укажите время её работы".into());
        }
        let machine = minutes * self.read("rate", "Ставка")? / D::from(60);
        Ok((minutes, machine, wear))
    }

    fn meter_price(&self, depth: D) -> Result<D, String> {
        if self
            .fields
            .get("meter_price")
            .is_some_and(|s| !s.trim().is_empty())
        {
            return self.positive("meter_price", "цену метра контура");
        }
        let material = self
            .fields
            .get("material")
            .ok_or("Укажите материал")?
            .trim()
            .to_lowercase();
        let mut rates = BTreeMap::new();
        for row in &self.cut_prices {
            if row.name.trim().to_lowercase() == material {
                rates.insert(
                    number(&row.depth, "Глубина до")?,
                    number(&row.value, "Цена реза")?,
                );
            }
        }
        rates
            .range(depth..)
            .next()
            .map(|(_, rate)| *rate)
            .filter(|r| *r > D::ZERO)
            .ok_or_else(|| "Укажите цену метра контура или добавьте ставку по глубине".into())
    }

    pub fn cut_parameters(&self) -> Result<(D, D), String> {
        let thickness = self.positive("sz", "толщину листа")?;
        let depth = if self.partial_cut {
            self.positive("cut_depth", "глубину реза")?
        } else {
            thickness
        };
        if depth > thickness {
            return Err("Глубина реза превышает толщину листа".into());
        }
        Ok((depth, self.meter_price(depth)?))
    }

    fn cut_cost(&self) -> Result<Cut, String> {
        let length = self.positive("length", "длину реза на партию")?;
        let (depth, rate) = self.cut_parameters()?;
        let cost = length.checked_mul(rate).ok_or(OVERFLOW)?;
        if cost > D::from(1_000_000_000_000_000i64) {
            return Err(OVERFLOW.into());
        }
        Ok(Cut {
            depth,
            length,
            cost,
            rate,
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
        if !self.by_length {
            self.positive("sz", "толщину листа")?;
        }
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
        let (minutes, machine, tools, cut) = if self.by_length {
            (D::ZERO, D::ZERO, Vec::new(), Some(self.cut_cost()?))
        } else {
            let (minutes, machine, wear) = self.tool_costs()?;
            (minutes, machine, wear, None)
        };
        let wear: D = tools.iter().map(|tool| tool.cost).sum();
        let tax = self.read("tax", "Налог")?;
        let markup = self.read("markup", "Наценка")?;
        if tax >= D::from(100) || markup > D::from(10000) {
            return Err("Проверьте проценты. Налог должен быть меньше 100%".into());
        }
        let material = area
            .checked_mul(self.read("price", "Цена листа")?)
            .ok_or(OVERFLOW)?
            / sheet;
        let setup = self.read("setup_minutes", "Время наладки")?
            * self.read("setup_rate", "Ставка наладки")?
            / D::from(60);
        let prep = setup
            + self.read("prep_minutes", "Время подготовки")?
                * self.read("prep_rate", "Ставка подготовки")?
                / D::from(60);
        let changes = self.tool_changes();
        let change_cost = if changes == 0 {
            D::ZERO
        } else {
            self.read("tool_change", "Смена фрезы")? * D::from(changes)
        };
        let fixed = prep + change_cost;
        let finish = self.read("finish_minutes", "Время постобработки")?
            * self.read("finish_rate", "Ставка постобработки")?
            / D::from(60);
        let minimum = self.read("min", "Минимум")?;
        let charged_material = if self.customer_material {
            D::ZERO
        } else {
            material
        };
        let variable = machine + wear + cut.as_ref().map_or(D::ZERO, |c| c.cost) + finish * n;
        if variable.is_zero() && fixed.is_zero() && charged_material.is_zero() {
            return Err("Укажите стоимость работ или материала".into());
        }
        let costs = BatchCosts {
            fixed,
            variable,
            material: charged_material,
            whole_sheet: self.whole_sheet,

            markup,
            tax,
            minimum,
        };
        let mode = usize::from(self.by_length);
        let work = cut.as_ref().map_or(minutes, |c| c.length);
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
            tools,
            prep,
            change_cost,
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
    pub depth: D,
    pub length: D,
    pub rate: D,
    pub cost: D,
}

#[derive(Debug)]
pub struct ToolWear {
    pub minutes: D,
    pub percent: D,
    pub cost: D,
}

#[derive(Debug)]
pub struct Report {
    pub tools: Vec<ToolWear>,
    pub cut: Option<Cut>,
    pub qty: u32,
    pub quotes: Vec<Quote>,
    pub material: D,
    pub machine: D,
    pub wear: D,
    pub prep: D,
    pub change_cost: D,
    pub finish: D,
    pub tax: D,
    pub capacity: D,
}

impl Report {
    pub fn current(&self) -> &Quote {
        self.quotes.iter().find(|q| q.qty == self.qty).unwrap()
    }
}
