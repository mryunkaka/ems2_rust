use laravel::prelude::*;
use laravel::view::View;

pub async fn csrf_token() -> View {
    view("csrf_token", ())
}
