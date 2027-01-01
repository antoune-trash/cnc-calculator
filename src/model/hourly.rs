use super::*;

pub const COST_FIELDS: &[(&str, &str)] = &[
    ("rate_mode", "Источник ставки"),
    ("operator_mode", "Учёт оператора"),
    ("days", "Дней в месяц"),
    ("shift", "Часов в день"),
    ("load", "Загрузка, %"),
    ("purchase", "Цена станка, ₽"),
    ("extras", "Доп. затраты, ₽"),
    ("years", "Срок амортизации, лет"),
    ("consumption", "Средняя мощность, кВт"),
    ("tariff", "Тариф, ₽/кВт·ч"),
    ("service", "Обслуживание, ₽/год"),
    ("rent", "Аренда, ₽"),
    ("heat", "Отопление, ₽"),
    ("light", "Освещение, ₽"),
    ("software", "Программы, ₽"),
    ("other", "Прочие расходы, ₽"),
    ("salary", "Оплата, ₽/мес."),
    ("involvement", "Участие, %"),
];

pub fn check_cost_field(key: &str, value: &str, title: &str) -> Result<(), String> {
    match key {
        "rate_mode" if value == "cost" => return Ok(()),
        "operator_mode" if matches!(value, "share" | "fixed") => return Ok(()),
        "rate_mode" | "operator_mode" => return Err(title.into()),
        _ => {}
    }
    let n = number(value, title)?;
    let max = match key {
        "days" => 31,
        "shift" => 24,
        "load" | "involvement" => 100,
        _ => return Ok(()),
    };
    if n > D::from(max) {
        return Err(format!("«{title}» — максимум {max}"));
    }
    Ok(())
}

#[derive(Debug)]
pub struct HourCost {
    pub hours: D,
    pub parts: [D; 5],
    pub total: D,
}

pub fn hour_cost(f: &Fields) -> Result<HourCost, String> {
    let get = |key: &str| -> Result<D, String> {
        let title = COST_FIELDS.iter().find(|p| p.0 == key).unwrap().1;
        let Some(v) = f.get(key) else {
            return Ok(D::ZERO);
        };
        check_cost_field(key, v, title)?;
        number(v, title)
    };
    let hundred = D::from(100);
    let scheduled = get("days")? * get("shift")?;
    let hours = scheduled * get("load")? / hundred;
    if hours.is_zero() {
        return Err("Укажите рабочие дни, часы и загрузку больше нуля".into());
    }
    let per_hour = |amount: D| {
        amount
            .checked_div(hours)
            .filter(|v| *v <= D::from(1_000_000_000))
            .ok_or("Слишком высокая ставка. Проверьте загрузку и расходы")
    };
    let investment = get("purchase")? + get("extras")?;
    let years = get("years")?;
    if investment > D::ZERO && years.is_zero() {
        return Err("Укажите срок амортизации больше нуля".into());
    }
    let depreciation = if investment.is_zero() {
        D::ZERO
    } else {
        per_hour(investment / (years * D::from(12)))?
    };
    let kw = get("consumption")?;
    let tariff = get("tariff")?;
    if kw.is_zero() != tariff.is_zero() {
        return Err("Укажите среднюю мощность и тариф вместе".into());
    }
    let overhead = get("rent")? + get("heat")? + get("light")? + get("software")? + get("other")?;
    let operator = match f.get("operator_mode").map(String::as_str) {
        Some("share") => {
            let share = get("involvement")?;
            if share.is_zero() || get("salary")?.is_zero() {
                return Err("Укажите оплату и участие оператора".into());
            }
            get("salary")? * share / hundred / scheduled
        }
        Some("fixed") => {
            let pay = get("salary")?;
            if pay.is_zero() {
                return Err("Укажите оплату оператора".into());
            }
            per_hour(pay)?
        }
        _ => D::ZERO,
    };
    let parts = [
        depreciation,
        kw * tariff,
        per_hour(get("service")? / D::from(12))?,
        per_hour(overhead)?,
        operator,
    ];
    let total = parts.iter().sum::<D>().round_dp(2).normalize();
    if total.is_zero() {
        return Err("Добавьте расходы для расчёта ставки".into());
    }
    if total > D::from(1_000_000_000) {
        return Err("Ставка превышает допустимую. Проверьте расходы".into());
    }
    Ok(HourCost {
        hours,
        parts,
        total,
    })
}

impl Preset {
    pub fn cost_rate(&self) -> Option<D> {
        self.machine.get("rate_mode")?;
        hour_cost(&self.machine).ok().map(|c| c.total)
    }
    pub fn rate_and_source(&self) -> (String, &'static str) {
        match self.cost_rate() {
            Some(n) => (n.to_string(), "cost"),
            None => (self.value.clone(), "manual"),
        }
    }
}
