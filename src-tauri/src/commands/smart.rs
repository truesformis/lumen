//! Smart-result commands: calculator, unit and currency conversion, native
//! system commands, extension commands, and the exchange-rate refresh
//! controls.

use std::sync::Arc;

use tauri::{AppHandle, State};

use crate::database::Database;
use crate::extensions::{self, ExtensionsState};
use crate::smart::currency::{self, CurrencyShared, CurrencyStatus};
use crate::smart::{self, SmartResult};

#[tauri::command]
pub fn smart_query(
    query: String,
    lang: Option<String>,
    app: AppHandle,
    db: State<'_, Arc<Database>>,
    currency_shared: State<'_, Arc<CurrencyShared>>,
    extensions_state: State<'_, Arc<ExtensionsState>>,
) -> Vec<SmartResult> {
    let language = lang.unwrap_or_else(|| "en".into());
    let (mut results, currency_hit) = {
        let conn = db.reader();
        let results = smart::evaluate(&query, &conn);
        let currency_hit = results.iter().any(|result| result.category == "currency");
        (results, currency_hit)
    };
    if currency_hit {
        // Refresh stale rates in the background; this never blocks the query.
        currency::refresh_in_background(
            app,
            db.inner().clone(),
            currency_shared.inner(),
            false,
        );
    }
    if let Some(command) = crate::syscmd::evaluate(&query, &language) {
        results.push(command);
    }
    results.extend(extensions::evaluate_commands(
        db.inner(),
        extensions_state.inner(),
        &query,
        &language,
    ));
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
        crate::database::settings::set_bool(&conn, "currency.auto_refresh", enabled)?;
    }
    let conn = db.reader();
    Ok(currency::status(&conn))
}
