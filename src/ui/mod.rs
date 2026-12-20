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
    fields: Editor,
    tools: Vec<Editor>,
    customer_material: bool,
    whole_sheet: bool,
    by_length: bool,
    tiers: [Rows; 2],
    plywood: Rows,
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
        let (tables, history, errors) = storage::load(&storage::directory());
        let o = Order::blank([tables[5].clone(), tables[6].clone()], tables[7].clone());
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
            fields: editors(o.fields, w, cx),
            tiers: o.tiers,
            plywood: o.plywood,
            tools: vec![],
            customer_material: false,
            whole_sheet: false,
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
            warning: errors.join(" · "),
        }
    }

    fn order(&self, cx: &App) -> Order {
        Order {
            fields: values(&self.fields, cx),
            tools: self.tools.iter().map(|e| values(e, cx)).collect(),
            tiers: self.tiers.clone(),
            plywood: self.plywood.clone(),
            customer_material: self.customer_material,
            whole_sheet: self.whole_sheet,
            by_length: self.by_length,
        }
    }

    fn open(&mut self, order: Order, w: &mut Window, cx: &mut Context<Self>) {
        self.customer_material = order.customer_material;
        self.whole_sheet = order.whole_sheet;
        self.by_length = order.by_length;
        self.fields = editors(order.fields, w, cx);
        self.tools = order.tools.into_iter().map(|t| editors(t, w, cx)).collect();
        self.tiers = order.tiers;
        self.plywood = order.plywood;
        self.page = Page::Order;
        self.details = false;
        self.notice.clear();
        cx.notify()
    }
}
