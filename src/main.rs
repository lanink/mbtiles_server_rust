type Pool = ::r2d2::Pool<::r2d2_sqlite::SqliteConnectionManager>;
pub type Connection = ::r2d2::PooledConnection<::r2d2_sqlite::SqliteConnectionManager>;

///
/// 初始化地形路径
///
fn initialize_terrain_path() -> String {
    let mut terrain = std::env::var("TERRAIN_BASE_PATH").expect("TERRAIN_BASE_PATH should be set");

    if !terrain.ends_with("/") {
        terrain.push('/');
    }

    terrain
}

///
/// 初始化mbtiles数据库连接池
///
fn initialize_db_pool() -> Pool {
    let conn_spec = std::env::var("TILE_BASE_PATH").expect("TILE_BASE_PATH should be set");
    let manager = ::r2d2_sqlite::SqliteConnectionManager::file(conn_spec);
    Pool::new(manager).unwrap()
}

///
/// 执行sql查询
///
async fn execute(
    pool: &Pool,
    zoom_level: String,
    tile_column: String,
    tile_row: String,
) -> Result<Vec<u8>, actix_web::Error> {
    let pool = pool.clone();
    let conn = ::actix_web::web::block(move || pool.get())
        .await?
        .map_err(::actix_web::error::ErrorInternalServerError)?;

    let data = ::actix_web::web::block(move || {
        let mut stmt = conn.prepare("
        SELECT tile_data FROM tiles WHERE zoom_level = :zoom_level AND tile_column = :tile_column AND tile_row = :tile_row
        ").unwrap();

        let mut rows = stmt
            .query(&[
                (":zoom_level", zoom_level.as_str()),
                (":tile_column", tile_column.as_str()),
                (":tile_row", tile_row.as_str()),
            ])
            .unwrap();

        let mut bytes = vec![];

        while let Some(row) = rows.next().unwrap() {
            bytes = row.get(0).unwrap();
        }

        bytes
    }).await.unwrap();

    Ok(data)
}

///
/// 获取瓦片
///
#[::actix_web::get("/tile/{z}/{x}/{y}.png")]
async fn get_tile(
    pool: ::actix_web::web::Data<Pool>,
    info: ::actix_web::web::Path<(u32, i64, i64)>,
) -> impl ::actix_web::Responder {
    let info = info.into_inner();
    let zoom_level = info.0;
    let tile_column = info.1;
    let tile_row = info.2;
    let tile_row = 2_i64.pow(zoom_level) - tile_row - 1;

    let data = execute(
        &pool,
        zoom_level.to_string(),
        tile_column.to_string(),
        tile_row.to_string(),
    )
    .await
    .unwrap();

    ::log::info!("http://127.0.0.1:8080/tile/{}/{}/{}.png", zoom_level,tile_column,tile_row);

    ::actix_web::HttpResponse::Ok()
        .content_type(::actix_web::http::header::ContentType::png())
        .body(data)
}

///
/// 获取地形
///
#[::actix_web::get("/terrain/{tail:.*}")]
async fn get_terrain(
    terrain: ::actix_web::web::Data<String>,
    info: ::actix_web::web::Path<String>,
) -> impl ::actix_web::Responder {
    let info = info.into_inner();
    ::log::info!("{}", terrain.to_string() + &info);
    ::actix_files::NamedFile::open(terrain.to_string() + &info)
}

///
/// 获取地形
///
#[::actix_web::get("/gaode/{tail:.*}")]
async fn get_gaode_tile(info: ::actix_web::web::Path<String>) -> impl ::actix_web::Responder {
    let info = info.into_inner();
    let gaode = String::from("D:/Share/Map/gaode/");
    ::log::info!("{}", gaode.to_string() + &info);
    ::actix_files::NamedFile::open(gaode + &info)
}

///
/// 开启地图瓦片服务
///
#[::actix_web::main]
async fn main() -> std::io::Result<()> {
    // 准备环境变量
    ::dotenvy::dotenv().ok();

    // 初始化日志配置
    ::env_logger::init_from_env(env_logger::Env::new().default_filter_or("info"));

    // 初始化连接池，mbtiles
    let pool = initialize_db_pool();

    // 读取地形服务地址
    let terrain = initialize_terrain_path();

    // TODO 读取服务地址信息
    let host = "127.0.0.1";
    let port = 8080;
    let workers = 2;
    let origin_url = std::env::var("ORIGIN_URL").unwrap_or(String::from("http://localhost:1420"));

    ::log::info!("starting HTTP server at http://{}:{}", host, port);

    // 开启web服务
    ::actix_web::HttpServer::new(move || {
        ::actix_web::App::new()
            .wrap(
                ::actix_cors::Cors::default()
                    .allowed_origin(&origin_url)
                    .allowed_methods(vec!["GET"])
                    .allowed_headers(vec![
                        ::actix_web::http::header::AUTHORIZATION,
                        ::actix_web::http::header::ACCEPT,
                    ])
                    .allowed_header(::actix_web::http::header::CONTENT_TYPE)
                    .supports_credentials()
                    .max_age(3600),
            )
            .app_data(::actix_web::web::Data::new(pool.clone()))
            .app_data(::actix_web::web::Data::new(terrain.clone()))
            .service(get_tile)
            .service(get_terrain)
            .service(get_gaode_tile)
    })
    .bind((host, port))?
    .workers(workers)
    .run()
    .await
}
