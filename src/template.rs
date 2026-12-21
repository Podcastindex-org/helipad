use axum::{
    http::StatusCode,
    response::{Html, IntoResponse, Response},
};

use handlebars::Handlebars;
use serde::Serialize;
use std::fs;

//A handlebars template file and the data to render it with
pub struct HtmlTemplate<'a, T>(pub &'a str, pub T);

impl<T> IntoResponse for HtmlTemplate<'_, T>
where
    T: Serialize,
{
    fn into_response(self) -> Response {
        let reg = Handlebars::new();

        let doc = match fs::read_to_string(self.0) {
            Ok(doc) => doc,
            Err(e) => {
                eprintln!("** Unable to open template file {}: {}.\n", self.0, e);
                return (StatusCode::INTERNAL_SERVER_ERROR, "Unable to open template file").into_response();
            }
        };

        let doc_rendered = match reg.render_template(&doc, &self.1) {
            Ok(rendered) => rendered,
            Err(e) => {
                eprintln!("** Unable to render template {}: {}.\n", self.0, e);
                return (StatusCode::INTERNAL_SERVER_ERROR, "Unable to render template").into_response();
            }
        };

        Html(doc_rendered).into_response()
    }
}
