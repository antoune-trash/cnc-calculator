use crate::{D, model::*, storage};

fn test_dir(prefix: &str) -> std::path::PathBuf {
    std::path::PathBuf::from("target").join(format!(
        "{prefix}-{}-{}",
        std::process::id(),
        chrono::Local::now().timestamp_nanos_opt().unwrap()
    ))
}

#[test]
fn saving_same_named_order_replaces_file() {
    let path = std::path::PathBuf::from("target").join(format!(
        "cnc-overwrite-{}-{}",
        std::process::id(),
        chrono::Local::now().timestamp_nanos_opt().unwrap()
    ));
    let mut order = example();
    order.fields.insert("title".into(), "Заказ".into());
    let first = storage::save_order(&path, order.clone()).unwrap();
    order.fields.insert("title".into(), " заказ ".into());
    order.fields.insert("rate".into(), "1100".into());
    let second = storage::save_order(&path, order.clone()).unwrap();
    assert_eq!(first.path, second.path);
    let (_, history, errors) = storage::load(&path);
    assert!(errors.is_empty(), "{errors:?}");
    assert_eq!(history.len(), 1);
    assert_eq!(history[0].order, order);
    std::fs::remove_file(&second.path).unwrap();
    assert!(storage::load(&path).1.is_empty());
    std::fs::remove_dir_all(path).unwrap();
}
fn example() -> Order {
    let tiers = vec![
        Preset {
            name: "0".into(),
            value: "1".into(),
            ..Default::default()
        },
        Preset {
            name: "40".into(),
            value: "0.95".into(),
            ..Default::default()
        },
    ];
    let mut o = Order::blank([tiers.clone(), tiers], vec![]);
    o.fields.insert("min".into(), "0".into());
    o.fields.insert("material".into(), "МДФ".into());

    for (k, v) in [
        ("qty", "10"),
        ("price", "8000"),
        ("x", "450"),
        ("y", "600"),
        ("prep_minutes", "30"),
        ("prep_rate", "600"),
        ("finish_minutes", "1"),
        ("finish_rate", "600"),
        ("tax", "6"),
    ] {
        o.fields.insert(k.into(), v.into());
    }
    o.tools.push(Fields::from([
        ("name".into(), "Фреза".into()),
        ("price".into(), "450".into()),
        ("minutes".into(), "40".into()),
    ]));
    o
}

#[test]
fn tool_time_and_material_modes() {
    let mut o = example();

    let base = o.calculate().unwrap();
    assert_eq!(base.machine, D::from(600));
    assert_eq!(base.material, D::from(960));
    o.customer_material = true;
    let customer = o.calculate().unwrap();
    assert_eq!(customer.material, base.material);
    assert_eq!(base.current().cost - customer.current().cost, D::from(960));
    o.customer_material = false;
    o.whole_sheet = true;
    o.fields.insert("x".into(), "".into());
    o.fields.insert("y".into(), "".into());
    let whole = o.calculate().unwrap();
    assert_eq!(whole.material, D::from(8000));
    assert_eq!(whole.current().percent, D::from(100));
    assert_eq!(
        whole.quotes[0].cost
            - (whole.current().cost - D::from(8000) - D::from(300)) / D::from(10)
            - D::from(300),
        D::from(8000)
    );
}
#[test]
fn cost_and_tiers() {
    let r = example().calculate().unwrap();
    let q = r.current();
    assert_eq!(r.material, D::from(960));
    assert_eq!(r.machine, D::from(600));
    assert_eq!(r.wear, D::from(25));
    assert_eq!(q.cost, D::from(1985));
    assert_eq!(q.total, D::from(2720));
    assert_eq!(q.profit, D::new(5718, 1));
    assert_eq!(q.percent, D::from(12));
    assert_eq!(
        r.quotes.iter().map(|q| q.qty).collect::<Vec<_>>(),
        [1, 10, 83]
    );
    assert_eq!(r.quotes[0].cost, D::new(4685, 1));
    assert_eq!(r.quotes[0].total, D::from(648));
    assert_eq!(r.quotes[2].mult, D::new(95, 2));
    assert!(r.quotes[2].percent <= D::from(100));
}
#[test]
fn tool_changes_are_fixed_per_batch() {
    let mut o = example();
    assert_eq!(o.calculate().unwrap().change_cost, D::ZERO);
    o.tools.extend([o.tools[0].clone(), o.tools[0].clone()]);
    let charged = o.calculate().unwrap();
    assert_eq!(charged.change_cost, D::from(40));
    o.fields.insert("tool_change".into(), "0".into());
    let free = o.calculate().unwrap();
    for (a, b) in charged.quotes.iter().zip(&free.quotes) {
        assert_eq!(a.cost - b.cost, D::from(40));
    }
    o.fields.insert("tool_change".into(), "-1".into());
    assert!(o.calculate().is_err());
    o.by_length = true;
    o.fields.insert("length".into(), "30".into());
    o.fields.insert("meter_price".into(), "50".into());
    assert_eq!(o.calculate().unwrap().change_cost, D::ZERO);
}

#[test]
fn individual_tools() {
    let mut o = example();
    o.tools.push(Fields::from([
        ("name".into(), "Вторая".into()),
        ("minutes".into(), "20".into()),
        ("price".into(), "900".into()),
    ]));
    let report = o.calculate().unwrap();
    assert_eq!(report.wear, D::from(50));
    assert_eq!(report.tools[0].cost, D::from(25));
    assert_eq!(report.tools[1].cost, D::from(25));
    assert_eq!(report.tools[1].percent.round_dp(2), D::new(278, 2));
    o.tools[1].insert("minutes".into(), "-1".into());
    assert!(o.calculate().is_err());
}
#[test]
fn validation() {
    for (k, v) in [
        ("x", "0"),
        ("qty", "1.5"),
        ("y", "1501"),
        ("tax", "100"),
        ("price", "NaN"),
        ("life", "0"),
        ("rate", "10+"),
        ("x", ""),
        ("sx", "10000000000"),
    ] {
        let mut o = example();
        o.fields.insert(k.into(), v.into());
        assert!(o.calculate().is_err(), "{k} {v}");
    }
    let mut o = example();
    o.tiers[0][1].name = "0,0".into();
    assert!(o.calculate().is_err());
    o.tiers[0].clear();
    assert!(o.calculate().is_err());
}
#[test]
fn minimum_rounds_up() {
    let mut o = example();
    o.fields.insert("min".into(), "4001".into());
    let r = o.calculate().unwrap();
    assert_eq!(r.current().total, D::from(5320));
    assert!(r.current().minimum);
}
#[test]
fn full_sheet_and_rotation() {
    let mut o = example();
    o.fields.insert("sx".into(), "600".into());
    o.fields.insert("sy".into(), "450".into());
    let r = o.calculate().unwrap();
    assert_eq!(r.capacity, D::from(10));
    assert_eq!(r.current().percent, D::from(100));
    assert_eq!(r.quotes.len(), 2);
}
#[test]
fn catalog_and_order_roundtrip() {
    let path = std::path::PathBuf::from("target").join(format!(
        "cnc-test-{}-{}",
        std::process::id(),
        chrono::Local::now().timestamp_nanos_opt().unwrap()
    ));
    let (mut tables, history, errors) = storage::load(&path);
    assert!(history.is_empty() && errors.is_empty(), "{errors:?}");
    let mut o = example();
    o.tiers = [tables[5].clone(), tables[6].clone()];
    o.cut_prices = tables[7].clone();
    storage::save_order(&path, o.clone()).unwrap();
    tables[7][0].value = "26".into();
    storage::save_catalog(&path, 7, tables[7].clone()).unwrap();
    tables[5][0].value = "1,2".into();
    storage::save_catalog(&path, 5, tables[5].clone()).unwrap();
    std::fs::write(path.join("orders/broken.toml"), "bad[").unwrap();
    let mut incomplete = storage::load(&path).1.pop().unwrap();
    incomplete.order.fields.remove("tool_change");
    std::fs::write(
        path.join("orders/incomplete.toml"),
        toml::to_string(&incomplete).unwrap(),
    )
    .unwrap();
    let (loaded, history, errors) = storage::load(&path);
    assert_eq!(history.len(), 1);
    assert_eq!(errors.len(), 2);
    assert!(errors.iter().any(|e| e.contains("incomplete.toml")));
    assert_eq!(history[0].order, o);
    assert_eq!(loaded, tables);
    for material in &tables[0] {
        for qty in ["1", "10", "50"] {
            o.fields.insert("life".into(), material.value.clone());
            o.fields.insert("material".into(), material.name.clone());
            o.fields.insert("qty".into(), qty.into());
            let r = o.calculate().unwrap();
            for q in &r.quotes {
                assert_eq!(q.unit * D::from(q.qty), q.total);
                assert!(q.profit >= D::ZERO && q.percent <= D::from(100));
            }
        }
    }
    std::fs::remove_dir_all(path).unwrap();
}

#[test]
fn length_pricing() {
    let mut o = example();
    o.by_length = true;
    o.tools.clear();
    for (k, v) in [
        ("length", "2,5"),
        ("meter_price", "180"),
        ("rate", ""),
        ("life", ""),
    ] {
        o.fields.insert(k.into(), v.into());
    }
    let report = o.calculate().unwrap();
    o.tiers[1][1].name = "2,5".into();
    assert_eq!(o.calculate().unwrap().current().mult, D::new(95, 2));
    let cut = report.cut.as_ref().unwrap();
    assert_eq!(cut.rate, D::from(180));
    assert_eq!(cut.cost, D::from(450));
    assert_eq!(report.current().cost, report.material + D::from(850));
    o.customer_material = true;
    let report = o.calculate().unwrap();
    assert_eq!(report.quotes[0].cost, D::from(355));
    assert_eq!(report.current().cost, D::from(850));
    o.partial_cut = true;
    o.fields.insert("cut_depth".into(), "2.5".into());
    assert_eq!(o.calculate().unwrap().current().mult, D::new(95, 2));
    o.fields.insert("cut_depth".into(), "0".into());
    assert!(o.calculate().is_err());
}

#[test]
fn workload_controls_markup() {
    let mut o = example();
    o.fields.insert("qty".into(), "100".into());
    o.tools[0].insert("minutes".into(), "5".into());
    assert_eq!(o.calculate().unwrap().current().mult, D::ONE);
    o.tools[0].insert("minutes".into(), "300".into());
    let report = o.calculate().unwrap();
    assert_eq!(report.current().mult, D::new(95, 2));
    assert_eq!(report.quotes[1].qty, 14);
    assert_eq!(report.quotes[1].mult, D::new(95, 2));
}

#[test]
fn several_thresholds_crossed_by_one_part_use_the_highest() {
    let mut order = example();
    order.tiers[0][1].name = "3,9".into();
    order.tiers[0].insert(
        0,
        Preset {
            name: "4".into(),
            value: "0.8".into(),
            ..Default::default()
        },
    );
    let report = order.calculate().unwrap();
    assert_eq!(report.quotes[0].qty, 1);
    assert_eq!(report.quotes[0].mult, D::new(8, 1));
    assert_eq!(report.quotes.len(), 3);
}

#[test]
fn excessive_cut_workload_returns_an_error_without_overflowing() {
    let mut order = example();
    order.by_length = true;
    for (key, value) in [
        ("x", "1"),
        ("y", "1"),
        ("sz", "1000000000"),
        ("length", "1000000000"),
        ("meter_price", "1000000000"),
    ] {
        order.fields.insert(key.into(), value.into());
    }
    assert_eq!(
        order.calculate().unwrap_err(),
        "Слишком большие значения для расчёта"
    );
}

fn cut_prices_order() -> Order {
    let path = std::path::PathBuf::from("target").join(format!(
        "cut_prices-{}-{}",
        std::process::id(),
        chrono::Local::now().timestamp_nanos_opt().unwrap()
    ));
    let (tables, _, errors) = storage::load(&path);
    assert!(errors.is_empty(), "{errors:?}");
    std::fs::remove_dir_all(path).unwrap();
    let mut o = Order::blank([tables[5].clone(), tables[6].clone()], tables[7].clone());
    o.by_length = true;
    for (key, value) in [("length", "30"), ("x", "500"), ("y", "500"), ("sz", "18")] {
        o.fields.insert(key.into(), value.into());
    }
    o
}

#[test]
fn contour_prices_for_thirty_meters() {
    let mut o = cut_prices_order();
    o.cut_prices.reverse();
    for (thickness, total) in [
        ("6", 1465),
        ("8", 1889),
        ("10", 2044),
        ("12", 2545),
        ("18", 2699),
    ] {
        o.fields.insert("sz".into(), thickness.into());
        let r = o.calculate().unwrap();
        assert_eq!(r.current().total, D::from(total), "{} мм", thickness);
    }
    let report = o.calculate().unwrap();
    assert_eq!(report.current().cost, D::from(2100));
    assert_eq!(report.current().profit, D::from(599));
    for field in ["rate", "life", "speed", "tool_price"] {
        o.fields.remove(field);
    }
    assert_eq!(o.calculate().unwrap().current().total, D::from(2699));
    o.fields.insert("sz".into(), "30.01".into());
    assert!(o.calculate().is_err());
}

#[test]
fn service_minimum_excludes_stock() {
    let mut o = cut_prices_order();
    o.fields.insert("length".into(), "1".into());
    o.fields.insert("price".into(), "9000".into());
    assert_eq!(o.calculate().unwrap().current().total, D::from(1800));
    o.whole_sheet = true;
    assert_eq!(o.calculate().unwrap().current().total, D::from(12200));
    o.customer_material = true;
    assert_eq!(o.calculate().unwrap().current().total, D::from(500));
    o.fields.insert("min".into(), "0".into());
    assert_eq!(o.calculate().unwrap().current().total, D::from(91));
}

#[test]
fn any_material_supports_contour_rates_and_manual_override() {
    let mut order = cut_prices_order();
    order.fields.insert("material".into(), "Новый".into());
    assert!(order.calculate().is_err());
    let rate = Preset {
        name: "новый".into(),
        depth: "18".into(),
        value: "50".into(),
        ..Default::default()
    };
    order.cut_prices.push(rate.clone());
    assert!(validate(7, &order.cut_prices).is_ok());
    assert_eq!(order.calculate().unwrap().current().cost, D::from(1500));
    order.fields.insert("meter_price".into(), "40".into());
    assert_eq!(order.calculate().unwrap().current().cost, D::from(1200));
    order.fields.insert("meter_price".into(), "0".into());
    assert!(order.calculate().is_err());
    order.cut_prices.push(rate);
    assert!(validate(7, &order.cut_prices).is_err());
}

#[test]
fn depth_selects_rate_but_discount_uses_contour_length() {
    let mut o = cut_prices_order();
    let full = o.calculate().unwrap();
    o.partial_cut = true;
    o.fields.insert("cut_depth".into(), "6".into());
    let shallow = o.calculate().unwrap();
    assert_eq!(shallow.current().cost, D::from(1140));
    assert_eq!(full.current().mult, shallow.current().mult);
    o.fields.insert("cut_depth".into(), "6,01".into());
    assert_eq!(o.calculate().unwrap().current().cost, D::from(1470));
    o.fields.insert("cut_depth".into(), "19".into());
    assert!(o.calculate().is_err());
    o.partial_cut = false;
    o.fields.insert("sz".into(), "6".into());
    assert_eq!(o.calculate().unwrap().current().cost, D::from(1140));
}

#[test]
fn material_catalog_is_independent_of_depth_rates() {
    let path = std::path::PathBuf::from("target").join(format!(
        "cnc-rates-{}-{}",
        std::process::id(),
        chrono::Local::now().timestamp_nanos_opt().unwrap()
    ));
    let (tables, _, errors) = storage::load(&path);
    assert!(errors.is_empty(), "{errors:?}");
    let mut order = Order::blank([tables[5].clone(), tables[6].clone()], tables[7].clone());
    for m in &tables[0] {
        order.fields.insert("material".into(), m.name.clone());
        assert!(order.cut_parameters().is_ok(), "{}", m.name);
    }
    let mut materials = tables[0].clone();
    materials.remove(0);
    storage::save_catalog(&path, 0, materials).unwrap();
    let (after, _, errors) = storage::load(&path);
    assert!(errors.is_empty());
    assert_eq!(after[7], tables[7]);
    std::fs::remove_dir_all(path).unwrap();
}

#[test]
fn empty_rate_table_names_persist() {
    let path = std::path::PathBuf::from("target").join(format!(
        "rate-table-names-{}-{}",
        std::process::id(),
        chrono::Local::now().timestamp_nanos_opt().unwrap()
    ));
    let names = vec!["Новый материал".to_owned()];
    storage::save_rate_table_names(&path, &names).unwrap();
    assert_eq!(storage::load_rate_table_names(&path).unwrap(), names);
    storage::save_rate_table_names(&path, &[]).unwrap();
    assert!(storage::load_rate_table_names(&path).unwrap().is_empty());
    std::fs::remove_dir_all(path).unwrap();
}

#[test]
fn setup_is_charged_once_for_batch() {
    let mut order = example();
    order.fields.insert("qty".into(), "10".into());
    let base = order.calculate().unwrap().prep;
    order.fields.insert("setup_minutes".into(), "30".into());
    order.fields.insert("setup_rate".into(), "600".into());
    assert_eq!(order.calculate().unwrap().prep - base, D::from(300));
}

#[test]
fn order_requires_explicit_flags() {
    let text = toml::to_string(&example()).unwrap();
    for flag in ["use_global = true", "partial_cut = false"] {
        assert!(toml::from_str::<Order>(&text.replace(flag, "")).is_err());
    }
}

#[test]
fn calculator_defaults_roundtrip() {
    let path = std::path::PathBuf::from("target").join(format!("defaults-{}", std::process::id()));
    let mut fields = calculator_defaults();
    fields.insert("rate".into(), "850,50".into());
    storage::save_defaults(&path, &fields).unwrap();
    assert_eq!(storage::load_defaults(&path).unwrap(), fields);
    std::fs::write(path.join("calculator.toml"), "rate = '850'").unwrap();
    assert!(storage::load_defaults(&path).is_err());
    std::fs::remove_file(path.join("calculator.toml")).unwrap();
    std::fs::remove_dir(path).unwrap();
}
#[test]
fn hourly_cost_components_and_limits() {
    let mut f: Fields = [
        ("days", "22"),
        ("shift", "8"),
        ("load", "60"),
        ("purchase", "300000"),
        ("extras", "50000"),
        ("years", "5"),
        ("service", "30000"),
        ("consumption", "2,9"),
        ("tariff", "7"),
        ("rent", "20000"),
        ("other", "2000"),
        ("operator_mode", "share"),
        ("salary", "80000"),
        ("involvement", "50"),
    ]
    .into_iter()
    .map(|(k, v)| (k.into(), v.into()))
    .collect();
    let c = hour_cost(&f).unwrap();
    assert_eq!(c.hours, D::new(1056, 1));
    assert_eq!(c.total, D::new(53482, 2));
    f.insert("operator_mode".into(), "fixed".into());
    assert_eq!(hour_cost(&f).unwrap().parts[4], D::from(80000) / c.hours);
    f.remove("operator_mode");
    assert!(hour_cost(&f).unwrap().parts[4].is_zero());
    for (key, value) in [
        ("load", "101"),
        ("load", "0"),
        ("days", "32"),
        ("shift", "25"),
        ("tariff", "0"),
        ("years", "0"),
        ("rent", "-1"),
    ] {
        let mut bad = f.clone();
        bad.insert(key.into(), value.into());
        assert!(hour_cost(&bad).is_err(), "{key}={value}");
    }
}

#[test]
fn hourly_mode_and_saved_order_are_independent() {
    let root = test_dir("hourly");
    let (mut tables, _, _) = storage::load(&root);
    let machine = &mut tables[MACHINES][0];
    machine.value = "901".into();
    machine.machine.insert("rate_mode".into(), "cost".into());
    assert_eq!(machine.rate_and_source(), ("901".into(), "manual"));
    for (key, value) in [
        ("days", "20"),
        ("shift", "8"),
        ("load", "50"),
        ("rent", "40000"),
    ] {
        machine.machine.insert(key.into(), value.into());
    }
    storage::save_catalog(&root, MACHINES, tables[MACHINES].clone()).unwrap();
    let (mut tables, _, errors) = storage::load(&root);
    assert!(errors.is_empty(), "{errors:?}");
    let machine = &mut tables[MACHINES][0];
    let (rate, source) = machine.rate_and_source();
    assert_eq!((rate.as_str(), source), ("500", "cost"));
    let mut automatic_only = machine.clone();
    automatic_only.value.clear();
    validate(MACHINES, &vec![automatic_only.clone()]).unwrap();
    automatic_only.machine.remove("load");
    assert!(validate(MACHINES, &vec![automatic_only]).is_err());
    let mut order = example();
    order
        .fields
        .insert("machine_name".into(), machine.name.clone());
    order.fields.insert("rate".into(), rate);
    order.fields.insert("machine_source".into(), source.into());
    storage::save_order(&root, order).unwrap();
    machine.machine.remove("rate_mode");
    assert_eq!(machine.rate_and_source(), ("901".into(), "manual"));
    storage::save_catalog(&root, MACHINES, tables[MACHINES].clone()).unwrap();
    let (_, orders, errors) = storage::load(&root);
    assert!(errors.is_empty(), "{errors:?}");
    let saved = orders[0].snapshot();
    assert!(!saved.use_global);
    assert_eq!(saved.fields["rate"], "500");
    assert_eq!(saved.fields["machine_source"], "cost");
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn machine_settings_roundtrip() {
    let path = std::path::PathBuf::from("target").join(format!(
        "machine-{}-{}",
        std::process::id(),
        chrono::Local::now().timestamp_nanos_opt().unwrap()
    ));
    let (mut tables, _, errors) = storage::load(&path);
    assert!(errors.is_empty(), "{errors:?}");
    let rows = &mut tables[2];
    rows[0].machine.insert("power_kw".into(), "2,2".into());
    rows[0].machine.insert("change_type".into(), "auto".into());
    storage::save_catalog(&path, 2, rows.clone()).unwrap();
    assert_eq!(&storage::load(&path).0[2], rows);
    rows[0].machine.insert("min_rpm".into(), "9000".into());
    rows[0].machine.insert("max_rpm".into(), "8000".into());
    assert!(storage::save_catalog(&path, 2, rows.clone()).is_err());
    assert!(!storage::load(&path).0[2][0].machine.contains_key("min_rpm"));
    std::fs::remove_dir_all(path).unwrap();
}
