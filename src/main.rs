use investment_app::{config::Config, store, web};
use std::env;

#[tokio::main]
async fn main() {
    if let Err(error) = run().await {
        eprintln!("{error}");
        std::process::exit(1);
    }
}

async fn run() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = env::args().skip(1);
    let command = args.next().unwrap_or_else(|| "web".to_string());
    match command.as_str() {
        "worker" => println!("worker: 아직 구현 전 (골격)"),
        "web" => {
            let config = Config::from_env();
            let url = config
                .database_url
                .as_deref()
                .ok_or("INVEST_DATABASE_URL is required")?;
            let pool = store::connect(url).await?;
            let listener = tokio::net::TcpListener::bind(&config.bind_addr).await?;
            println!("listening on {}", config.bind_addr);
            axum::serve(listener, web::router(pool)).await?;
        }
        "bootstrap-admin" => {
            let email = args
                .next()
                .ok_or("usage: bootstrap-admin <email> <display_name>")?;
            let display_name = args
                .next()
                .ok_or("usage: bootstrap-admin <email> <display_name>")?;
            if args.next().is_some() {
                return Err("unexpected argument".into());
            }
            let config = Config::from_env();
            let url = config
                .database_url
                .as_deref()
                .ok_or("INVEST_DATABASE_URL is required")?;
            let pool = store::connect(url).await?;
            let password = rpassword::prompt_password("Initial admin password: ")?;
            store::bootstrap_admin(&pool, &email, &display_name, password).await?;
            println!("administrator created");
        }
        "invite" => {
            let admin_email = args
                .next()
                .ok_or("usage: invite <admin_email> <invitee_email>")?;
            let email = args
                .next()
                .ok_or("usage: invite <admin_email> <invitee_email>")?;
            if args.next().is_some() {
                return Err("unexpected argument".into());
            }
            let config = Config::from_env();
            let url = config
                .database_url
                .as_deref()
                .ok_or("INVEST_DATABASE_URL is required")?;
            let pool = store::connect(url).await?;
            let password = rpassword::prompt_password("Admin password: ")?;
            let token = store::issue_invitation(&pool, admin_email, password, &email).await?;
            // Deliberately delivered once to the local operator, never persisted.
            println!("{token}");
        }
        _ => return Err("unknown command (web|worker|bootstrap-admin|invite)".into()),
    }
    Ok(())
}
