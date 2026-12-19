use serde::Serialize;

pub const ALL_MODULES: &[&str] = &["crm", "erp", "cpm", "hcm", "bi", "pm", "scm", "itsm"];

pub const COL_RECORDS: u32 = 1;
pub const COL_META: u32 = 2;
pub const META_REC: u32 = 1;

#[derive(Clone, Copy, Debug)]
pub struct EntityDef {
    pub module: &'static str,
    pub entity: &'static str,
    pub title_fields: &'static [&'static str],
    pub required: &'static [&'static str],
}

pub const ENTITIES: &[EntityDef] = &[
    EntityDef {
        module: "crm",
        entity: "customers",
        title_fields: &["name", "company"],
        required: &["name"],
    },
    EntityDef {
        module: "crm",
        entity: "leads",
        title_fields: &["name", "company", "stage"],
        required: &["name", "stage"],
    },
    EntityDef {
        module: "crm",
        entity: "followups",
        title_fields: &["subject", "customer"],
        required: &["subject"],
    },
    EntityDef {
        module: "erp",
        entity: "invoices",
        title_fields: &["number", "client"],
        required: &["number", "client"],
    },
    EntityDef {
        module: "erp",
        entity: "products",
        title_fields: &["sku", "name"],
        required: &["sku", "name"],
    },
    EntityDef {
        module: "erp",
        entity: "purchase_orders",
        title_fields: &["number", "supplier"],
        required: &["number", "supplier"],
    },
    EntityDef {
        module: "cpm",
        entity: "budgets",
        title_fields: &["department", "period"],
        required: &["department", "period"],
    },
    EntityDef {
        module: "cpm",
        entity: "reports",
        title_fields: &["title", "period"],
        required: &["title"],
    },
    EntityDef {
        module: "hcm",
        entity: "employees",
        title_fields: &["name", "role"],
        required: &["name", "role"],
    },
    EntityDef {
        module: "hcm",
        entity: "time_entries",
        title_fields: &["employee", "date"],
        required: &["employee", "date"],
    },
    EntityDef {
        module: "hcm",
        entity: "leave_requests",
        title_fields: &["employee", "leave_type"],
        required: &["employee", "leave_type"],
    },
    EntityDef {
        module: "bi",
        entity: "snapshots",
        title_fields: &["title", "period"],
        required: &["title"],
    },
    EntityDef {
        module: "pm",
        entity: "projects",
        title_fields: &["name", "owner"],
        required: &["name"],
    },
    EntityDef {
        module: "pm",
        entity: "tasks",
        title_fields: &["title", "project", "assignee"],
        required: &["title", "status"],
    },
    EntityDef {
        module: "scm",
        entity: "warehouses",
        title_fields: &["name", "location"],
        required: &["name"],
    },
    EntityDef {
        module: "scm",
        entity: "bins",
        title_fields: &["code", "warehouse"],
        required: &["code", "warehouse"],
    },
    EntityDef {
        module: "scm",
        entity: "movements",
        title_fields: &["sku", "warehouse", "direction"],
        required: &["sku", "direction", "qty"],
    },
    EntityDef {
        module: "scm",
        entity: "shipments",
        title_fields: &["reference", "destination"],
        required: &["reference", "destination"],
    },
    EntityDef {
        module: "itsm",
        entity: "tickets",
        title_fields: &["title", "category", "requester"],
        required: &["title", "priority"],
    },
];

pub fn entity_def(module: &str, entity: &str) -> Option<&'static EntityDef> {
    ENTITIES
        .iter()
        .find(|e| e.module == module && e.entity == entity)
}

pub fn entities_for(module: &str) -> Vec<&'static EntityDef> {
    ENTITIES.iter().filter(|e| e.module == module).collect()
}

pub fn module_known(module: &str) -> bool {
    ALL_MODULES.contains(&module)
}

#[derive(Serialize)]
pub struct ModuleInfo {
    pub id: &'static str,
    pub entities: Vec<&'static str>,
}

pub fn module_catalog() -> Vec<ModuleInfo> {
    ALL_MODULES
        .iter()
        .map(|id| ModuleInfo {
            id,
            entities: entities_for(id).iter().map(|e| e.entity).collect(),
        })
        .collect()
}

pub fn search_blob(module: &str, entity: &str, data: &serde_json::Map<String, serde_json::Value>) -> String {
    let mut parts = vec![module.to_string(), entity.to_string()];
    if let Some(def) = entity_def(module, entity) {
        for field in def.title_fields {
            if let Some(v) = data.get(*field) {
                parts.push(value_text(v));
            }
        }
    }
    let mut keys: Vec<&String> = data.keys().collect();
    keys.sort();
    for key in keys {
        parts.push(key.clone());
        parts.push(value_text(&data[key]));
    }
    parts.join(" ")
}

pub fn title_of(module: &str, entity: &str, data: &serde_json::Map<String, serde_json::Value>) -> String {
    if let Some(def) = entity_def(module, entity) {
        let mut bits = Vec::new();
        for field in def.title_fields {
            if let Some(v) = data.get(*field) {
                let t = value_text(v);
                if !t.is_empty() {
                    bits.push(t);
                }
            }
        }
        if !bits.is_empty() {
            return bits.join(" · ");
        }
    }
    format!("{module}/{entity}")
}

fn value_text(v: &serde_json::Value) -> String {
    match v {
        serde_json::Value::Null => String::new(),
        serde_json::Value::Bool(b) => b.to_string(),
        serde_json::Value::Number(n) => n.to_string(),
        serde_json::Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

pub fn validate_record(
    module: &str,
    entity: &str,
    data: &serde_json::Map<String, serde_json::Value>,
) -> Result<(), String> {
    let def = entity_def(module, entity).ok_or_else(|| format!("unknown entity {module}/{entity}"))?;
    for field in def.required {
        match data.get(*field) {
            None | Some(serde_json::Value::Null) => {
                return Err(format!("missing field: {field}"));
            }
            Some(serde_json::Value::String(s)) if s.trim().is_empty() => {
                return Err(format!("missing field: {field}"));
            }
            _ => {}
        }
    }
    Ok(())
}
