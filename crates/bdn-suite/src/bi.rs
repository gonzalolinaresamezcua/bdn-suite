use serde::Serialize;
use serde_json::{json, Map, Value};

use crate::store::{field_f64, field_str, Store, StoredRecord};

#[derive(Clone, Debug, Serialize)]
pub struct Kpi {
    pub id: String,
    pub value: f64,
    pub unit: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct Dashboard {
    pub kpis: Vec<Kpi>,
    pub charts: Value,
    pub modules: Vec<String>,
}

fn status_of(rec: &StoredRecord) -> String {
    field_str(&rec.data, "status").to_ascii_lowercase()
}

pub fn dashboard(store: &mut Store, enabled: &[String]) -> Result<Dashboard, String> {
    let records = store.all_records()?;
    let on = |m: &str| enabled.iter().any(|x| x == m);

    let mut revenue = 0.0;
    let mut pipeline = 0.0;
    let mut planned = 0.0;
    let mut actual = 0.0;
    let mut headcount = 0.0;
    let mut open_tasks = 0.0;
    let mut stock_value = 0.0;
    let mut open_tickets = 0.0;
    let mut payroll = 0.0;
    let mut invoice_paid = 0.0;
    let mut invoice_open = 0.0;
    let mut leads_by_stage: Map<String, Value> = Map::new();
    let mut tasks_by_status: Map<String, Value> = Map::new();
    let mut tickets_by_priority: Map<String, Value> = Map::new();

    for rec in &records {
        if !on(&rec.module) {
            continue;
        }
        match (rec.module.as_str(), rec.entity.as_str()) {
            ("erp", "invoices") => {
                let total = field_f64(&rec.data, "total");
                let st = status_of(rec);
                if st == "paid" || st == "cobrada" {
                    revenue += total;
                    invoice_paid += total;
                } else if st != "cancelled" && st != "anulada" {
                    invoice_open += total;
                }
            }
            ("erp", "products") => {
                stock_value += field_f64(&rec.data, "price") * field_f64(&rec.data, "stock");
            }
            ("crm", "leads") => {
                let stage = field_str(&rec.data, "stage").to_string();
                let value = field_f64(&rec.data, "value");
                if stage != "won" && stage != "lost" && stage != "ganado" && stage != "perdido" {
                    pipeline += value;
                }
                let slot = leads_by_stage.entry(stage).or_insert(json!(0.0));
                *slot = json!(slot.as_f64().unwrap_or(0.0) + value);
            }
            ("cpm", "budgets") => {
                planned += field_f64(&rec.data, "planned");
                actual += field_f64(&rec.data, "actual");
            }
            ("hcm", "employees") => {
                headcount += 1.0;
                payroll += field_f64(&rec.data, "salary");
            }
            ("pm", "tasks") => {
                let st = status_of(rec);
                if st != "done" && st != "hecho" {
                    open_tasks += 1.0;
                }
                let slot = tasks_by_status.entry(st).or_insert(json!(0));
                *slot = json!(slot.as_i64().unwrap_or(0) + 1);
            }
            ("itsm", "tickets") => {
                let st = status_of(rec);
                if st != "resolved" && st != "closed" && st != "resuelto" && st != "cerrado" {
                    open_tickets += 1.0;
                }
                let pr = field_str(&rec.data, "priority").to_string();
                let slot = tickets_by_priority.entry(pr).or_insert(json!(0));
                *slot = json!(slot.as_i64().unwrap_or(0) + 1);
            }
            _ => {}
        }
    }

    let variance = actual - planned;
    let profitability = revenue - actual;

    let mut kpis = Vec::new();
    if on("erp") {
        kpis.push(Kpi {
            id: "revenue".into(),
            value: revenue,
            unit: "EUR".into(),
        });
        kpis.push(Kpi {
            id: "open_invoices".into(),
            value: invoice_open,
            unit: "EUR".into(),
        });
    }
    if on("crm") {
        kpis.push(Kpi {
            id: "pipeline".into(),
            value: pipeline,
            unit: "EUR".into(),
        });
    }
    if on("cpm") {
        kpis.push(Kpi {
            id: "budget_planned".into(),
            value: planned,
            unit: "EUR".into(),
        });
        kpis.push(Kpi {
            id: "budget_actual".into(),
            value: actual,
            unit: "EUR".into(),
        });
        kpis.push(Kpi {
            id: "budget_variance".into(),
            value: variance,
            unit: "EUR".into(),
        });
        kpis.push(Kpi {
            id: "profitability".into(),
            value: profitability,
            unit: "EUR".into(),
        });
    }
    if on("hcm") {
        kpis.push(Kpi {
            id: "headcount".into(),
            value: headcount,
            unit: "count".into(),
        });
        kpis.push(Kpi {
            id: "payroll".into(),
            value: payroll,
            unit: "EUR".into(),
        });
    }
    if on("pm") {
        kpis.push(Kpi {
            id: "open_tasks".into(),
            value: open_tasks,
            unit: "count".into(),
        });
    }
    if on("scm") {
        kpis.push(Kpi {
            id: "stock_value".into(),
            value: stock_value,
            unit: "EUR".into(),
        });
    }
    if on("itsm") {
        kpis.push(Kpi {
            id: "open_tickets".into(),
            value: open_tickets,
            unit: "count".into(),
        });
    }

    Ok(Dashboard {
        kpis,
        charts: json!({
            "invoice_paid": invoice_paid,
            "invoice_open": invoice_open,
            "leads_by_stage": leads_by_stage,
            "tasks_by_status": tasks_by_status,
            "tickets_by_priority": tickets_by_priority,
            "budget": { "planned": planned, "actual": actual, "variance": variance }
        }),
        modules: enabled.to_vec(),
    })
}

pub fn dashboard_csv(dash: &Dashboard) -> String {
    let mut out = String::from("kpi,value,unit\n");
    for k in &dash.kpis {
        out.push_str(&format!("{},{},{}\n", k.id, k.value, k.unit));
    }
    out
}

pub fn cpm_summary(store: &mut Store) -> Result<Value, String> {
    let budgets = store.list("cpm", "budgets")?;
    let mut rows = Vec::new();
    let mut planned = 0.0;
    let mut actual = 0.0;
    for b in budgets {
        let p = field_f64(&b.data, "planned");
        let a = field_f64(&b.data, "actual");
        planned += p;
        actual += a;
        rows.push(json!({
            "id": b.id,
            "department": field_str(&b.data, "department"),
            "period": field_str(&b.data, "period"),
            "planned": p,
            "actual": a,
            "variance": a - p,
            "variance_pct": if p.abs() < 1e-9 { 0.0 } else { ((a - p) / p) * 100.0 }
        }));
    }
    Ok(json!({
        "planned": planned,
        "actual": actual,
        "variance": actual - planned,
        "rows": rows
    }))
}

pub fn hcm_payroll(store: &mut Store) -> Result<Value, String> {
    let employees = store.list("hcm", "employees")?;
    let time = store.list("hcm", "time_entries")?;
    let leaves = store.list("hcm", "leave_requests")?;
    let mut total = 0.0;
    let mut rows = Vec::new();
    for e in &employees {
        let salary = field_f64(&e.data, "salary");
        total += salary;
        rows.push(json!({
            "id": e.id,
            "name": field_str(&e.data, "name"),
            "role": field_str(&e.data, "role"),
            "department": field_str(&e.data, "department"),
            "salary": salary
        }));
    }
    let hours: f64 = time.iter().map(|t| field_f64(&t.data, "hours")).sum();
    let pending_leave = leaves
        .iter()
        .filter(|l| {
            let st = field_str(&l.data, "status").to_ascii_lowercase();
            st == "pending" || st == "pendiente"
        })
        .count();
    Ok(json!({
        "headcount": employees.len(),
        "payroll_total": total,
        "hours_logged": hours,
        "pending_leave": pending_leave,
        "rows": rows
    }))
}

pub fn scm_alerts(store: &mut Store) -> Result<Value, String> {
    let products = store.list("erp", "products")?;
    let mut alerts = Vec::new();
    for p in products {
        let stock = field_f64(&p.data, "stock");
        let min = field_f64(&p.data, "min_stock");
        let threshold = if min > 0.0 { min } else { 5.0 };
        if stock <= threshold {
            alerts.push(json!({
                "id": p.id,
                "sku": field_str(&p.data, "sku"),
                "name": field_str(&p.data, "name"),
                "stock": stock,
                "min_stock": threshold
            }));
        }
    }
    Ok(json!({ "alerts": alerts, "count": alerts.len() }))
}
