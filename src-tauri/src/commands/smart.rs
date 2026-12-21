//! Smart-result commands: calculator, unit and currency conversion, and the
//! exchange-rate refresh controls.

use std::sync::Arc;

use tauri::{AppHandle, State};

use crate::database::Database;
use crate::smart::currency::{self, CurrencyShared, CurrencyStatus};
use crate::smart::{self, SmartResult};

#[tauri::command]
pub fn smart_query(
    query: String,
    app: AppHandle,
    db: State<'_, Arc<Database>>,
    currency_shared: State<'_, Arc<CurrencyShared>>,
) -> Vec<SmartResult> {
    let results = {
        let conn = db.reader();
        smart::evaluate(&query, &conn)
    };
    if results.iter().any(|result| result.category == "currency") {
        // Refresh stale rates in the background; this never blocks the query.
        currency::refresh_in_background(
            app,
            db.inner().clone(),
            currency_shared.inner(),
            false,
        );
    }
    results
}

#[tauri::command]
pub fn currency_status(db: State<'_, Arc<Database>>) -> CurrencyStatus {
    let conn = db.reader();
    currency::status(&conn)
}

/// Start a forced background refresh and return the status right away. The
/// interface reloads when `lumen://currency-updated` arrives.
#[tauri::command]
pub fn currency_refresh(
    app: AppHandle,
    db: State<'_, Arc<Database>>,
    shared: State<'_, Arc<CurrencyShared>>,
) -> CurrencyStatus {
    currency::refresh_in_background(app, db.inner().clone(), shared.inner(), true);
    let conn = db.reader();
    currency::status(&conn)
}

#[tauri::command]
pub fn currency_set_auto_refresh(
    enabled: bool,
    db: State<'_, Arc<Database>>,
) -> Result<CurrencyStatus, String> {
    {
        let conn = db.writer();
        currency::set_auto_refresh(&conn, enabled)?;
    }
    let conn = db.reader();
    Ok(currency::status(&conn))
}
