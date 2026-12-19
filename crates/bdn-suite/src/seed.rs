use serde_json::{json, Map, Value};

use crate::store::Store;

fn obj(v: Value) -> Map<String, Value> {
    v.as_object().cloned().unwrap_or_default()
}

pub fn seed_demo(store: &mut Store, force: bool) -> Result<usize, String> {
    if store.seeded() && !force {
        return Ok(0);
    }
    if store.seeded() && force {
        // Keep existing records; add another demo batch only if empty of CRM customers.
        let existing = store.list("crm", "customers")?;
        if !existing.is_empty() {
            return Ok(0);
        }
    }

    let mut n = 0usize;
    let mut add = |store: &mut Store, module: &str, entity: &str, data: Value| -> Result<(), String> {
        store.create(module, entity, obj(data))?;
        n += 1;
        Ok(())
    };

    add(store, "crm", "customers", json!({"name":"Lucía Herrera","company":"Norte Logística SL","email":"lucia@nortelogistica.es","phone":"+34 600 111 201","status":"active","notes":"Cliente estratégico de almacén"}))?;
    add(store, "crm", "customers", json!({"name":"Marc Vidal","company":"Vidriera Mediterránea","email":"marc@vidriera.example","phone":"+34 600 111 202","status":"active","notes":"Renueva contrato anual"}))?;
    add(store, "crm", "customers", json!({"name":"Elena Ruiz","company":"Clínica Horizonte","email":"elena@horizonte.example","phone":"+34 600 111 203","status":"active","notes":"Interesada en módulo ITSM"}))?;
    add(store, "crm", "leads", json!({"name":"Pablo Serra","company":"Serra Foods","stage":"qualified","value":18000,"notes":"Demo ERP la próxima semana"}))?;
    add(store, "crm", "leads", json!({"name":"Inés Molina","company":"Molina Legal","stage":"proposal","value":9200,"notes":"Propuesta HCM enviada"}))?;
    add(store, "crm", "leads", json!({"name":"Hugo Peña","company":"Peña Retail","stage":"new","value":4500,"notes":"Contacto feria Valencia"}))?;
    add(store, "crm", "leads", json!({"name":"Nora Campos","company":"Campos Energía","stage":"won","value":24000,"notes":"Cerrado en noviembre"}))?;
    add(store, "crm", "followups", json!({"subject":"Llamada renovación Norte","customer":"Norte Logística SL","date":"2026-12-18","notes":"Confirmar ampliación de licencias"}))?;
    add(store, "crm", "followups", json!({"subject":"Enviar caso de éxito","customer":"Clínica Horizonte","date":"2026-12-20","notes":"Adjuntar dashboard BI"}))?;

    add(store, "erp", "products", json!({"sku":"BDN-TERM-01","name":"Terminal de fichaje","price":189.0,"stock":42,"min_stock":10,"unit":"ud"}))?;
    add(store, "erp", "products", json!({"sku":"BDN-SCAN-02","name":"Escáner de almacén","price":320.0,"stock":8,"min_stock":10,"unit":"ud"}))?;
    add(store, "erp", "products", json!({"sku":"BDN-LIC-CRM","name":"Licencia CRM anual","price":960.0,"stock":120,"min_stock":20,"unit":"lic"}))?;
    add(store, "erp", "products", json!({"sku":"BDN-ETIQ","name":"Rollo etiquetas térmicas","price":14.5,"stock":4,"min_stock":15,"unit":"rollo"}))?;
    add(store, "erp", "invoices", json!({"number":"F-2026-0142","client":"Norte Logística SL","subtotal":62000.0,"vat":13020.0,"total":75020.0,"status":"paid","date":"2026-11-30"}))?;
    add(store, "erp", "invoices", json!({"number":"F-2026-0158","client":"Vidriera Mediterránea","subtotal":15000.0,"vat":3150.0,"total":18150.0,"status":"sent","date":"2026-12-10"}))?;
    add(store, "erp", "invoices", json!({"number":"F-2026-0161","client":"Clínica Horizonte","subtotal":28000.0,"vat":5880.0,"total":33880.0,"status":"paid","date":"2026-12-12"}))?;
    add(store, "erp", "invoices", json!({"number":"F-2026-0164","client":"Campos Energía","subtotal":24000.0,"vat":5040.0,"total":29040.0,"status":"draft","date":"2026-12-17"}))?;
    add(store, "erp", "purchase_orders", json!({"number":"PO-8841","supplier":"Iberia Devices","total":2560.0,"status":"received","notes":"20 escáneres"}))?;
    add(store, "erp", "purchase_orders", json!({"number":"PO-8850","supplier":"Papelera Levante","total":290.0,"status":"open","notes":"Etiquetas y consumibles"}))?;

    add(store, "cpm", "budgets", json!({"department":"Ventas","period":"2026-Q4","planned":42000.0,"actual":39850.0,"notes":"Campaña cierre de año"}))?;
    add(store, "cpm", "budgets", json!({"department":"Operaciones","period":"2026-Q4","planned":31000.0,"actual":33420.0,"notes":"Horas extra de almacén"}))?;
    add(store, "cpm", "budgets", json!({"department":"IT","period":"2026-Q4","planned":18000.0,"actual":16210.0,"notes":"Renovación de portátiles aplazada"}))?;
    add(store, "cpm", "budgets", json!({"department":"RRHH","period":"2026-Q4","planned":9000.0,"actual":8750.0,"notes":"Formación interna"}))?;
    add(store, "cpm", "reports", json!({"title":"Cierre Q4 preliminar","period":"2026-Q4","notes":"Desvío en operaciones por picos de demanda"}))?;

    add(store, "hcm", "employees", json!({"name":"Ana Beltrán","role":"Directora comercial","department":"Ventas","email":"ana@bdnsuite.example","salary":42000.0,"status":"active"}))?;
    add(store, "hcm", "employees", json!({"name":"Diego Navarro","role":"Técnico de soporte","department":"IT","email":"diego@bdnsuite.example","salary":28000.0,"status":"active"}))?;
    add(store, "hcm", "employees", json!({"name":"Carmen Ortiz","role":"Responsable de almacén","department":"Operaciones","email":"carmen@bdnsuite.example","salary":31000.0,"status":"active"}))?;
    add(store, "hcm", "employees", json!({"name":"Javier Soler","role":"Controller","department":"Finanzas","email":"javier@bdnsuite.example","salary":36000.0,"status":"active"}))?;
    add(store, "hcm", "time_entries", json!({"employee":"Ana Beltrán","date":"2026-12-18","clock_in":"08:55","clock_out":"17:40","hours":8.5,"notes":"Visita cliente"}))?;
    add(store, "hcm", "time_entries", json!({"employee":"Diego Navarro","date":"2026-12-18","clock_in":"09:02","clock_out":"18:10","hours":8.8,"notes":"Guardia helpdesk"}))?;
    add(store, "hcm", "leave_requests", json!({"employee":"Carmen Ortiz","leave_type":"vacation","from":"2026-12-24","to":"2026-12-31","status":"approved","notes":"Vacaciones Navidad"}))?;
    add(store, "hcm", "leave_requests", json!({"employee":"Javier Soler","leave_type":"personal","from":"2026-12-22","to":"2026-12-22","status":"pending","notes":"Asunto familiar"}))?;

    add(store, "bi", "snapshots", json!({"title":"Cuadro de mando diciembre","period":"2026-12","notes":"Ingresos recurrentes y pipeline"}))?;

    add(store, "pm", "projects", json!({"name":"Implantación Norte Logística","owner":"Ana Beltrán","status":"active","due":"2027-02-15","notes":"Go-live almacén"}))?;
    add(store, "pm", "projects", json!({"name":"Portal de empleados","owner":"Diego Navarro","status":"active","due":"2027-01-20","notes":"Fichajes y vacaciones"}))?;
    add(store, "pm", "tasks", json!({"title":"Migrar maestros de clientes","project":"Implantación Norte Logística","assignee":"Ana Beltrán","status":"in_progress","due":"2026-12-22","notes":"Validar duplicados"}))?;
    add(store, "pm", "tasks", json!({"title":"Configurar impresoras de etiquetas","project":"Implantación Norte Logística","assignee":"Carmen Ortiz","status":"todo","due":"2026-12-28","notes":"Probar rollo térmico"}))?;
    add(store, "pm", "tasks", json!({"title":"Diseñar flujo de vacaciones","project":"Portal de empleados","assignee":"Diego Navarro","status":"done","due":"2026-12-12","notes":"Aprobado por RRHH"}))?;
    add(store, "pm", "tasks", json!({"title":"Pruebas de fichaje móvil","project":"Portal de empleados","assignee":"Diego Navarro","status":"todo","due":"2027-01-08","notes":"Incluir modo offline"}))?;

    add(store, "scm", "warehouses", json!({"name":"Almacén Valencia","location":"Paterna","notes":"Hub principal"}))?;
    add(store, "scm", "warehouses", json!({"name":"Almacén Madrid","location":"Getafe","notes":"Cross-dock"}))?;
    add(store, "scm", "bins", json!({"code":"VLC-A-01","warehouse":"Almacén Valencia","notes":"Terminales"}))?;
    add(store, "scm", "bins", json!({"code":"VLC-B-04","warehouse":"Almacén Valencia","notes":"Consumibles"}))?;
    add(store, "scm", "bins", json!({"code":"MAD-C-02","warehouse":"Almacén Madrid","notes":"Escáneres"}))?;
    add(store, "scm", "movements", json!({"sku":"BDN-SCAN-02","warehouse":"Almacén Valencia","bin":"VLC-A-01","qty":6,"direction":"in","date":"2026-12-15","notes":"Recepción PO-8841"}))?;
    add(store, "scm", "movements", json!({"sku":"BDN-ETIQ","warehouse":"Almacén Valencia","bin":"VLC-B-04","qty":10,"direction":"out","date":"2026-12-16","notes":"Pedido Norte"}))?;
    add(store, "scm", "shipments", json!({"reference":"SH-1902","destination":"Norte Logística SL","status":"in_transit","items":"12 terminales","notes":"Entrega 20 dic"}))?;
    add(store, "scm", "shipments", json!({"reference":"SH-1908","destination":"Clínica Horizonte","status":"preparing","items":"licencias CRM","notes":"Pendiente packing"}))?;

    add(store, "itsm", "tickets", json!({"title":"Impresora de oficina sin tóner","description":"La impresora de recepción no imprime etiquetas","priority":"medium","sla":"8h","category":"hardware","status":"open","requester":"Recepción","resolution":""}))?;
    add(store, "itsm", "tickets", json!({"title":"Error al fichar desde el móvil","description":"La app de fichajes cierra sesión al registrar salida","priority":"high","sla":"4h","category":"software","status":"in_progress","requester":"Ana Beltrán","resolution":""}))?;
    add(store, "itsm", "tickets", json!({"title":"Impresora de almacén atasca etiquetas","description":"Atasco recurrente en rollo térmico del muelle","priority":"medium","sla":"8h","category":"hardware","status":"resolved","requester":"Carmen Ortiz","resolution":"Se limpió el rodillo y se cambió el rollo BDN-ETIQ"}))?;
    add(store, "itsm", "tickets", json!({"title":"VPN lenta en delegación Madrid","description":"Latencia alta al abrir el ERP","priority":"low","sla":"24h","category":"network","status":"resolved","requester":"Javier Soler","resolution":"Se cambió el túnel al nodo de Valencia"}))?;
    add(store, "itsm", "tickets", json!({"title":"Usuario bloqueado en CRM","description":"Tres intentos fallidos de acceso","priority":"high","sla":"4h","category":"access","status":"closed","requester":"Marc Vidal","resolution":"Restablecida contraseña y MFA"}))?;

    store.mark_seeded()?;
    Ok(n)
}
