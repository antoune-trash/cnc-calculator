use crate::model::*;
use crate::pricing::Report;
use crate::storage::{self, Saved};
use gpui::{prelude::*, *};
use gpui_component::scroll::ScrollableElement;
use gpui_component::{
    IconName, Sizable,
    button::{Button, ButtonVariants},
    input::{Input, InputEvent, InputState},
    menu::{DropdownMenu, PopupMenuItem},
};
use rust_decimal::Decimal as D;
use std::collections::BTreeMap;
use std::time::Duration;
mod components;
mod journal;
mod layout;
mod order;
mod rates;
mod settings;
mod summary;
mod tools;
mod total;
use components::*;

pub(crate) const BG: u32 = 0x0d1016;
pub(crate) const PANEL: u32 = 0x202228;
pub(crate) const LINE: u32 = 0x303238;
const MUTED: u32 = 0xa2a6ae;
pub(crate) const BLUE: u32 = 0x67b7ee;
const MINT: u32 = 0x7adabe;
type Editor = BTreeMap<String, Entity<InputState>>;
#[derive(PartialEq, Clone, Copy)]
enum Page {
    Order,
    History,
    Settings,
}
pub(crate) struct Calc {
    page: Page,
    details: bool,
    open_sections: Vec<usize>,
    wear_open: bool,
    fields: Editor,
    defaults: Fields,
    saved_inputs: Editor,
    draft: Editor,
    defaults_error: String,
    use_global: bool,
    preferences: bool,
    tools: Vec<Editor>,
    customer_material: bool,
    whole_sheet: bool,
    partial_cut: bool,
    by_length: bool,
    tiers: [Rows; 2],
    cut_prices: Rows,
    rate_table_names: Vec<String>,
    rate_table_input: Entity<InputState>,
    rate_dialog: Option<(String, bool)>,
    create_rate_dialog: bool,
    create_rate_error: String,
    expanded_rates: std::collections::BTreeSet<String>,
    tables: Vec<Rows>,
    history: Vec<Saved>,
    history_search: Entity<InputState>,
    group: usize,
    edit: Vec<Vec<Editor>>,
    errors: Vec<String>,
    notice: String,
    delete_order: Option<std::path::PathBuf>,
    notice_id: u64,
    warning: String,
}

impl Calc {
    fn show_notice(&mut self, message: impl Into<String>, cx: &mut Context<Self>) {
        self.notice_id = self.notice_id.wrapping_add(1);
        let notice_id = self.notice_id;
        self.notice = message.into();
        cx.notify();
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_secs(5)).await;
            let _ = this.update(cx, |this, cx| {
                if this.notice_id == notice_id {
                    this.notice.clear();
                    cx.notify();
                }
            });
        })
        .detach();
    }
}

impl Calc {
    pub(crate) fn new(w: &mut Window, cx: &mut Context<Self>) -> Self {
        let (tables, history, mut errors) = storage::load(&storage::directory());
        let o = Order::blank([tables[5].clone(), tables[6].clone()], tables[7].clone());
        let defaults = storage::load_defaults(&storage::directory()).unwrap_or_else(|e| {
            errors.push(format!("Настройки расчёта · {e}"));
            calculator_defaults()
        });
        let (rate_table_names, rate_names_error) =
            match storage::load_rate_table_names(&storage::directory()) {
                Ok(names) => (names, String::new()),
                Err(e) => (vec![], format!("Не удалось загрузить таблицы ставок · {e}")),
            };
        let rate_table_input = cx.new(|cx| InputState::new(w, cx));
        let history_search =
            cx.new(|cx| InputState::new(w, cx).placeholder("Поиск по названию или материалу"));
        cx.subscribe(&history_search, |_, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        })
        .detach();
        Self {
            page: if history.is_empty() {
                Page::Order
            } else {
                Page::History
            },
            details: false,
            open_sections: vec![0, 1],
            wear_open: false,
            saved_inputs: editors(defaults.clone(), w, cx),
            draft: editors(defaults.clone(), w, cx),
            defaults,
            defaults_error: String::new(),
            use_global: true,
            preferences: false,
            fields: editors(o.fields, w, cx),
            tiers: o.tiers,
            cut_prices: o.cut_prices,
            rate_table_names,
            rate_table_input,
            rate_dialog: None,
            create_rate_dialog: false,
            create_rate_error: String::new(),
            expanded_rates: Default::default(),
            tools: vec![],
            customer_material: false,
            whole_sheet: false,
            partial_cut: false,
            by_length: false,
            group: 0,
            edit: tables
                .iter()
                .enumerate()
                .map(|(i, rows)| rows.iter().map(|r| catalog_editor(i, r, w, cx)).collect())
                .collect(),
            errors: vec![String::new(); tables.len()],
            tables,
            history,
            history_search,
            notice: String::new(),
            delete_order: None,
            notice_id: 0,
            warning: [errors.join(" · "), rate_names_error]
                .into_iter()
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join(" · "),
        }
    }

    fn order(&self, cx: &App) -> Order {
        let mut fields = values(&self.fields, cx);
        if self.use_global {
            fields.extend(self.defaults.clone());
        }
        Order {
            use_global: self.use_global,
            fields,
            tools: self.tools.iter().map(|e| values(e, cx)).collect(),
            tiers: self.tiers.clone(),
            cut_prices: self.cut_prices.clone(),
            customer_material: self.customer_material,
            whole_sheet: self.whole_sheet,
            partial_cut: self.partial_cut,
            by_length: self.by_length,
        }
    }

    fn open(&mut self, order: Order, w: &mut Window, cx: &mut Context<Self>) {
        self.customer_material = order.customer_material;
        self.whole_sheet = order.whole_sheet;
        self.partial_cut = order.partial_cut;
        self.by_length = order.by_length;
        self.preferences = false;
        self.use_global = order.use_global;
        self.fields = editors(order.fields, w, cx);
        self.tools = order.tools.into_iter().map(|t| editors(t, w, cx)).collect();
        self.tiers = order.tiers;
        self.cut_prices = order.cut_prices;
        self.page = Page::Order;
        self.details = false;
        self.notice.clear();
        cx.notify()
    }
}
