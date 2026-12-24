use std::fs::File;
use std::io;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use reqwest::blocking::Client;
use reqwest::header::{HeaderMap, HeaderValue, ACCEPT, ACCEPT_LANGUAGE, USER_AGENT};
use scraper::{Html, Selector};
use serde::Deserialize;

use crate::types::{WallQuery, Wallpaper, WallpaperDetail, WallpaperPage, WallpaperTag};

const API_MIN_INTERVAL: Duration = Duration::from_millis(1_400);

fn default_headers() -> HeaderMap {
    let mut headers = HeaderMap::new();
    headers.insert(
        USER_AGENT,
        HeaderValue::from_static(
            "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/125.0.0.0 Safari/537.36 Edg/125.0.0.0",
        ),
    );
    headers.insert(
        ACCEPT,
        HeaderValue::from_static(
            "text/html,application/xhtml+xml,application/xml;q=0.9,image/avif,image/webp,image/apng,*/*;q=0.8",
        ),
    );
    headers.insert(
        ACCEPT_LANGUAGE,
        HeaderValue::from_static("zh-CN,zh;q=0.9,en;q=0.8,en-GB;q=0.7,en-US;q=0.6"),
    );
    headers
}

fn build_client(proxy: Option<&str>) -> Result<Client, String> {
    let mut builder = Client::builder()
        .default_headers(default_headers())
        .connect_timeout(Duration::from_secs(15))
        .timeout(Duration::from_secs(120));
    if let Some(raw) = proxy.map(str::trim).filter(|value| !value.is_empty()) {
        let target =
            reqwest::Proxy::all(raw).map_err(|error| format!("代理地址格式无效: {error}"))?;
        builder = builder.proxy(target);
    }
    builder
        .build()
        .map_err(|error| format!("创建 HTTP 客户端失败: {error}"))
}

#[derive(Clone)]
pub struct Http {
    inner: Arc<Mutex<(Option<String>, Client)>>,
    api_next: Arc<Mutex<Instant>>,
}

impl Http {
    pub fn new(proxy: Option<String>) -> Self {
        let normalized = proxy
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty());
        let client = build_client(normalized.as_deref()).unwrap_or_else(|error| {
            eprintln!("初始化代理客户端失败，回退到无代理: {error}");
            build_client(None).expect("默认 HTTP 客户端创建失败")
        });
        Self {
            inner: Arc::new(Mutex::new((normalized, client))),
            api_next: Arc::new(Mutex::new(Instant::now())),
        }
    }

    pub fn client(&self) -> Client {
        let guard = self
            .inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        guard.1.clone()
    }

    pub fn set_proxy(&self, proxy: Option<&str>) -> Result<(), String> {
        let normalized = proxy
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_string);
        let client = build_client(normalized.as_deref())?;
        let mut guard = self
            .inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        *guard = (normalized, client);
        Ok(())
    }

    fn wait_api_slot(&self) {
        let now = Instant::now();
        let scheduled = {
            let mut next = self
                .api_next
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            let scheduled = if *next > now { *next } else { now };
            *next = scheduled + API_MIN_INTERVAL;
            scheduled
        };
        if scheduled > now {
            std::thread::sleep(scheduled - now);
        }
    }
}

#[derive(Debug, Default, Deserialize)]
struct ApiListResponse {
    #[serde(default)]
    data: Vec<ApiWallpaper>,
    #[serde(default)]
    meta: ApiMeta,
}

#[derive(Debug, Default, Deserialize)]
struct ApiDetailResponse {
    #[serde(default)]
    data: Option<ApiWallpaper>,
}

#[derive(Debug, Default, Deserialize)]
struct ApiMeta {
    #[serde(default)]
    last_page: u64,
    #[serde(default)]
    total: u64,
    #[serde(default)]
    seed: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
struct ApiUploader {
    #[serde(default)]
    username: String,
    #[serde(default)]
    group: String,
}

#[derive(Debug, Default, Deserialize)]
struct ApiThumbs {
    #[serde(default)]
    large: String,
    #[serde(default)]
    original: String,
    #[serde(default)]
    small: String,
}

#[derive(Debug, Default, Deserialize)]
struct ApiWallpaper {
    #[serde(default)]
    id: String,
    #[serde(default)]
    url: String,
    #[serde(default)]
    short_url: String,
    #[serde(default)]
    uploader: Option<ApiUploader>,
    #[serde(default)]
    category: String,
    #[serde(default)]
    purity: String,
    #[serde(default)]
    dimension_x: i32,
    #[serde(default)]
    dimension_y: i32,
    #[serde(default)]
    ratio: String,
    #[serde(default, rename = "file_size", alias = "size")]
    file_size: u64,
    #[serde(default)]
    file_type: String,
    #[serde(default)]
    created_at: String,
    #[serde(default)]
    colors: Vec<String>,
    #[serde(default)]
    path: String,
    #[serde(default)]
    thumbs: ApiThumbs,
    #[serde(default)]
    views: u64,
    #[serde(default)]
    favorites: u64,
    #[serde(default)]
    source: Option<String>,
    #[serde(default)]
    tags: Vec<ApiTag>,
}

#[derive(Debug, Default, Deserialize)]
struct ApiTag {
    #[serde(default)]
    id: u64,
    #[serde(default)]
    name: String,
}

impl ApiWallpaper {
    fn uploader_fields(&self) -> (String, String) {
        self.uploader
            .as_ref()
            .map(|uploader| (uploader.username.clone(), uploader.group.clone()))
            .unwrap_or_default()
    }

    fn into_wallpaper(self) -> Wallpaper {
        let (uploader, uploader_group) = self.uploader_fields();
        let page_url = if self.url.trim().is_empty() && !self.id.trim().is_empty() {
            format!("https://wallhaven.cc/w/{}", self.id.trim())
        } else {
            self.url.clone()
        };
        let thumbnail = [
            self.thumbs.large.as_str(),
            self.thumbs.original.as_str(),
            self.thumbs.small.as_str(),
            self.path.as_str(),
        ]
        .into_iter()
        .find(|value| !value.trim().is_empty())
        .unwrap_or_default()
        .to_string();
        let name = self
            .path
            .rsplit('/')
            .next()
            .filter(|value| !value.trim().is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| {
                let extension = match self.file_type.as_str() {
                    "image/png" => "png",
                    "image/webp" => "webp",
                    _ => "jpg",
                };
                format!("wallhaven-{}.{extension}", self.id)
            });
        Wallpaper {
            name,
            url: thumbnail,
            full_url: self.path,
            width: self.dimension_x,
            height: self.dimension_y,
            id: self.id,
            page_url,
            short_url: self.short_url,
            uploader,
            uploader_group,
            category: self.category,
            purity: self.purity,
            ratio: self.ratio,
            file_size: self.file_size,
            file_type: self.file_type,
            created_at: self.created_at,
            colors: self.colors,
            views: self.views,
            favorites: self.favorites,
        }
    }

    fn into_detail(self) -> WallpaperDetail {
        let (uploader, uploader_group) = self.uploader_fields();
        WallpaperDetail {
            id: self.id,
            uploader,
            uploader_group,
            category: self.category,
            purity: self.purity,
            ratio: self.ratio,
            file_size: self.file_size,
            file_type: self.file_type,
            created_at: self.created_at,
            colors: self.colors,
            views: self.views,
            favorites: self.favorites,
            source: self.source.filter(|value| !value.trim().is_empty()),
            tags: self
                .tags
                .into_iter()
                .filter(|tag| !tag.name.trim().is_empty())
                .map(|tag| WallpaperTag {
                    id: tag.id,
                    name: tag.name,
                })
                .collect(),
        }
    }
}

fn ensure_success(
    response: reqwest::blocking::Response,
    context: &str,
) -> Result<reqwest::blocking::Response, String> {
    let status = response.status();
    if status.is_success() {
        return Ok(response);
    }
    match status.as_u16() {
        429 => Err("Wallhaven API 请求过于频繁（每分钟最多 45 次），请稍后再试".to_string()),
        401 | 403 => Err(format!("{context}拒绝访问: HTTP {status}")),
        _ => Err(format!("{context}响应异常: HTTP {status}")),
    }
}

pub fn fetch_api_page(http: &Http, query: &WallQuery) -> Result<WallpaperPage, String> {
    http.wait_api_slot();
    let response = http
        .client()
        .get(query.api_url())
        .header(ACCEPT, "application/json")
        .timeout(Duration::from_secs(20))
        .send()
        .map_err(|error| format!("请求 Wallhaven API 失败: {error}"))?;
    let body = ensure_success(response, "Wallhaven API")?
        .text()
        .map_err(|error| format!("读取 API 响应失败: {error}"))?;
    parse_api_page(&body)
}

pub fn parse_api_page(body: &str) -> Result<WallpaperPage, String> {
    let response: ApiListResponse = serde_json::from_str(body)
        .map_err(|error| format!("解析 Wallhaven API 响应失败: {error}"))?;
    let items = response
        .data
        .into_iter()
        .map(ApiWallpaper::into_wallpaper)
        .filter(|item| !item.name.is_empty() && !item.full_url.is_empty())
        .collect();
    Ok(WallpaperPage {
        items,
        total: response.meta.total,
        last_page: response.meta.last_page,
        seed: response.meta.seed,
    })
}

pub fn parse_api_detail(body: &str) -> Result<WallpaperDetail, String> {
    parse_api_wallpaper_response(body).map(ApiWallpaper::into_detail)
}

pub fn parse_api_wallpaper(body: &str) -> Result<Wallpaper, String> {
    parse_api_wallpaper_response(body).map(ApiWallpaper::into_wallpaper)
}

fn parse_api_wallpaper_response(body: &str) -> Result<ApiWallpaper, String> {
    let response: ApiDetailResponse =
        serde_json::from_str(body).map_err(|error| format!("解析壁纸详情失败: {error}"))?;
    response
        .data
        .ok_or_else(|| "壁纸详情响应缺少 data".to_string())
}

fn fetch_api_wallpaper(http: &Http, id: &str) -> Result<ApiWallpaper, String> {
    let id = id.trim();
    if id.is_empty() || !id.bytes().all(|value| value.is_ascii_alphanumeric()) {
        return Err("无效的壁纸 ID".to_string());
    }
    http.wait_api_slot();
    let url = format!("https://wallhaven.cc/api/v1/w/{id}");
    let response = http
        .client()
        .get(url)
        .header(ACCEPT, "application/json")
        .timeout(Duration::from_secs(20))
        .send()
        .map_err(|error| format!("请求壁纸详情失败: {error}"))?;
    let body = ensure_success(response, "壁纸详情 API")?
        .text()
        .map_err(|error| format!("读取壁纸详情失败: {error}"))?;
    parse_api_wallpaper_response(&body)
}

pub fn fetch_detail(http: &Http, id: &str) -> Result<WallpaperDetail, String> {
    Ok(fetch_api_wallpaper(http, id)?.into_detail())
}

pub fn fetch_wallpaper(http: &Http, id: &str) -> Result<Wallpaper, String> {
    Ok(fetch_api_wallpaper(http, id)?.into_wallpaper())
}

pub fn wallpaper_id_from_url(input: &str) -> Option<String> {
    let url = reqwest::Url::parse(input.trim()).ok()?;
    if !matches!(url.scheme(), "http" | "https") {
        return None;
    }
    let host = url.host_str()?.to_ascii_lowercase();
    let mut segments = url.path_segments()?;
    let id = match host.as_str() {
        "wallhaven.cc" | "www.wallhaven.cc" => {
            if segments.next()? != "w" {
                return None;
            }
            segments.next()?
        }
        "whvn.cc" | "www.whvn.cc" => segments.next()?,
        _ => return None,
    };
    if id.is_empty()
        || !id.bytes().all(|value| value.is_ascii_alphanumeric())
        || segments.any(|segment| !segment.is_empty())
    {
        return None;
    }
    Some(id.to_string())
}

pub fn fetch_page(http: &Http, query: &WallQuery) -> Result<WallpaperPage, String> {
    match fetch_api_page(http, query) {
        Ok(page) => Ok(page),
        Err(error)
            if error.contains("429")
                || error.contains("HTTP 401")
                || error.contains("HTTP 403") =>
        {
            Err(error)
        }
        Err(api_error) => fetch_html_page(http, query).map_or_else(
            |html_error| Err(format!("{api_error}；网页回退也失败: {html_error}")),
            Ok,
        ),
    }
}

fn fetch_html_page(http: &Http, query: &WallQuery) -> Result<WallpaperPage, String> {
    let url = query.url();
    let response = http
        .client()
        .get(&url)
        .timeout(Duration::from_secs(30))
        .send()
        .map_err(|error| format!("请求 Wallhaven 失败: {error}"))?;
    if !response.status().is_success() {
        return Err(format!("Wallhaven 响应异常: HTTP {}", response.status()));
    }
    let body = response
        .text()
        .map_err(|error| format!("读取页面内容失败: {error}"))?;
    if body.contains("wallhaven.cc's taking a little nap") || body.contains("wallhaven.cc Status") {
        return Err("Wallhaven 官方服务器维护中，请稍后再试".to_string());
    }
    Ok(WallpaperPage {
        items: parse_wallpapers(&body)?,
        ..Default::default()
    })
}

pub fn parse_wallpapers(body: &str) -> Result<Vec<Wallpaper>, String> {
    let selector =
        |value: &str| Selector::parse(value).map_err(|error| format!("解析选择器失败: {error}"));
    let document = Html::parse_document(body);
    let main = document
        .select(&selector("main")?)
        .next()
        .ok_or_else(|| "页面结构异常：未找到壁纸列表".to_string())?;
    let section = main
        .select(&selector("section")?)
        .next()
        .ok_or_else(|| "页面结构异常：未找到壁纸分区".to_string())?;
    let list = section
        .select(&selector("ul")?)
        .next()
        .ok_or_else(|| "页面结构异常：未找到壁纸列表".to_string())?;
    let item_selector = selector("li")?;
    let image_selector = selector("img[data-src]")?;
    let resolution_selector = selector("span.wall-res")?;
    let png_selector = selector("span.png")?;
    let link_selector = selector("a[href*=\"/w/\"]")?;

    let mut wallpapers = Vec::new();
    for element in list.select(&item_selector) {
        let Some(image) = element.select(&image_selector).next() else {
            continue;
        };
        let Some(src) = image.value().attr("data-src") else {
            continue;
        };
        let (width, height) = element
            .select(&resolution_selector)
            .next()
            .map(|node| parse_resolution(&node.text().collect::<String>()))
            .unwrap_or((0, 0));
        let page_url = element
            .select(&link_selector)
            .find_map(|link| link.value().attr("href"))
            .unwrap_or_default()
            .to_string();
        let id = page_url
            .trim_end_matches('/')
            .rsplit('/')
            .next()
            .unwrap_or_default()
            .to_string();

        let full_src = src.replace("th.wallhaven.cc/small", "w.wallhaven.cc/full");
        let parts: Vec<&str> = full_src.rsplitn(3, '/').collect();
        if parts.len() != 3 {
            continue;
        }
        let tag = parts[1];
        let base_name = format!("wallhaven-{}", parts[0]);
        let is_png = element.select(&png_selector).next().is_some();
        let file_name = if is_png {
            match base_name.rsplit_once('.') {
                Some((stem, _)) => format!("{stem}.png"),
                None => format!("{base_name}.png"),
            }
        } else {
            base_name
        };
        let full_url = format!("https://w.wallhaven.cc/full/{tag}/{file_name}");
        wallpapers.push(Wallpaper {
            name: file_name,
            url: src.to_string(),
            full_url,
            width,
            height,
            id,
            page_url,
            ..Default::default()
        });
    }
    Ok(wallpapers)
}

fn parse_resolution(text: &str) -> (i32, i32) {
    let mut parts = text.split('x');
    let width = parts
        .next()
        .and_then(|value| value.trim().parse::<i32>().ok())
        .unwrap_or(0);
    let height = parts
        .next()
        .and_then(|value| value.trim().parse::<i32>().ok())
        .unwrap_or(0);
    (width, height)
}

pub fn fetch_image(http: &Http, url: &str) -> Result<Vec<u8>, String> {
    let response = http
        .client()
        .get(url)
        .timeout(Duration::from_secs(30))
        .send()
        .map_err(|error| format!("图片请求失败: {error}"))?;
    if !response.status().is_success() {
        return Err(format!("图片下载失败: HTTP {}", response.status()));
    }
    let bytes = response
        .bytes()
        .map_err(|error| format!("读取图片数据失败: {error}"))?;
    Ok(bytes.to_vec())
}

pub fn download_to(client: &Client, url: &str, dest: &Path) -> Result<(), String> {
    let mut response = client
        .get(url)
        .timeout(Duration::from_secs(180))
        .send()
        .map_err(|error| format!("下载失败: {error}"))?;
    if !response.status().is_success() {
        return Err(format!("下载失败: HTTP {}", response.status()));
    }
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent).map_err(|error| format!("创建下载目录失败: {error}"))?;
    }
    let file_name = dest
        .file_name()
        .and_then(|value| value.to_str())
        .ok_or_else(|| "下载文件名无效".to_string())?;
    let temp = dest.with_file_name(format!(".{file_name}.part"));
    if temp.exists() {
        let _ = std::fs::remove_file(&temp);
    }
    let mut file = File::create(&temp).map_err(|error| format!("创建临时文件失败: {error}"))?;
    if let Err(error) = io::copy(&mut response, &mut file) {
        drop(file);
        let _ = std::fs::remove_file(&temp);
        return Err(format!("读取下载内容失败: {error}"));
    }
    drop(file);
    if dest.exists() {
        std::fs::remove_file(dest).map_err(|error| format!("替换已有文件失败: {error}"))?;
    }
    if let Err(error) = std::fs::rename(&temp, dest) {
        let _ = std::fs::remove_file(&temp);
        return Err(format!("保存下载文件失败: {error}"));
    }
    Ok(())
}

pub fn test_proxy(proxy: &str) -> Result<u64, String> {
    let trimmed = proxy.trim();
    if trimmed.is_empty() {
        return Err("代理地址不能为空".to_string());
    }
    let target =
        reqwest::Proxy::all(trimmed).map_err(|error| format!("代理地址格式无效: {error}"))?;
    let client = Client::builder()
        .default_headers(default_headers())
        .proxy(target)
        .timeout(Duration::from_secs(6))
        .build()
        .map_err(|error| format!("创建测试客户端失败: {error}"))?;
    let start = Instant::now();
    let response = client
        .get("https://wallhaven.cc")
        .send()
        .map_err(|error| format!("代理连接测试失败: {error}"))?;
    if response.status().is_success() || response.status().is_redirection() {
        Ok(start.elapsed().as_millis() as u64)
    } else {
        Err(format!("代理连接异常，状态码: {}", response.status()))
    }
}

pub fn validate_proxy(proxy: &str) -> Result<(), String> {
    let trimmed = proxy.trim();
    let lower = trimmed.to_ascii_lowercase();
    if !(lower.starts_with("http://")
        || lower.starts_with("https://")
        || lower.starts_with("socks5://"))
    {
        return Err("代理格式错误，需以 http://、https:// 或 socks5:// 开头".to_string());
    }
    reqwest::Proxy::all(trimmed)
        .map(|_| ())
        .map_err(|error| format!("代理地址格式无效: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"
    <main>
      <section>
        <ul>
          <li>
            <figure>
              <a href="https://wallhaven.cc/w/abc123">
                <img data-src="https://th.wallhaven.cc/small/ab/abcdef.jpg" alt="">
              </a>
              <span class="wall-res">1920 x 1080</span>
            </figure>
          </li>
          <li>
            <figure>
              <a href="https://wallhaven.cc/w/def456">
                <img data-src="https://th.wallhaven.cc/small/cd/cdefgh.jpg" alt="">
              </a>
              <span class="png"></span>
              <span class="wall-res"> 2560 x 1440 </span>
            </figure>
          </li>
          <li><span>广告位</span></li>
        </ul>
      </section>
    </main>
    "#;

    #[test]
    fn parses_wallhaven_listing() {
        let items = parse_wallpapers(SAMPLE).expect("sample should parse");
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].name, "wallhaven-abcdef.jpg");
        assert_eq!(items[0].url, "https://th.wallhaven.cc/small/ab/abcdef.jpg");
        assert_eq!(
            items[0].full_url,
            "https://w.wallhaven.cc/full/ab/wallhaven-abcdef.jpg"
        );
        assert_eq!((items[0].width, items[0].height), (1920, 1080));
        assert_eq!(items[1].name, "wallhaven-cdefgh.png");
        assert_eq!(
            items[1].full_url,
            "https://w.wallhaven.cc/full/cd/wallhaven-cdefgh.png"
        );
        assert_eq!((items[1].width, items[1].height), (2560, 1440));
    }

    #[test]
    fn builds_search_url_with_optional_top_range() {
        let query = WallQuery {
            categories: 111,
            purity: 110,
            top_range: String::new(),
            sorting: "date_added".into(),
            order: "desc".into(),
            page: 2,
            ..Default::default()
        };
        let url = query.url();
        assert!(url.contains("sorting=date_added"));
        assert!(url.contains("page=2"));
        assert!(!url.contains("topRange"));

        let top = WallQuery {
            top_range: "6M".into(),
            sorting: "toplist".into(),
            ..query
        };
        assert!(top.url().contains("topRange=6M"));
    }

    #[test]
    fn builds_encoded_api_query_with_all_filters() {
        let query = WallQuery {
            q: "cyberpunk +city".into(),
            categories: 101,
            purity: 100,
            top_range: "3M".into(),
            sorting: "toplist".into(),
            order: "desc".into(),
            atleast: "2560x1440".into(),
            resolutions: "3840x2160,1920x1080".into(),
            ratios: "16x9".into(),
            colors: "336699".into(),
            seed: "abc123".into(),
            page: 3,
        };
        let url = reqwest::Url::parse(&query.api_url()).expect("valid API URL");
        assert_eq!(url.host_str(), Some("wallhaven.cc"));
        assert_eq!(url.path(), "/api/v1/search");
        let pairs = url
            .query_pairs()
            .map(|(key, value)| (key.into_owned(), value.into_owned()))
            .collect::<std::collections::HashMap<_, _>>();
        assert_eq!(pairs.get("q").map(String::as_str), Some("cyberpunk +city"));
        assert_eq!(pairs.get("categories").map(String::as_str), Some("101"));
        assert_eq!(pairs.get("atleast").map(String::as_str), Some("2560x1440"));
        assert_eq!(pairs.get("ratios").map(String::as_str), Some("16x9"));
        assert_eq!(pairs.get("colors").map(String::as_str), Some("336699"));
        assert_eq!(pairs.get("seed").map(String::as_str), Some("abc123"));
    }

    #[test]
    fn parses_api_listing_with_metadata_and_original_path() {
        let body = r##"{
          "data": [{
            "id": "abc123",
            "url": "https://wallhaven.cc/w/abc123",
            "short_url": "https://whvn.cc/abc123",
            "uploader": {"username": "tester", "group": "trusted"},
            "category": "general",
            "purity": "sfw",
            "dimension_x": 3840,
            "dimension_y": 2160,
            "resolution": "3840x2160",
            "ratio": "1.78",
            "file_size": 1234567,
            "file_type": "image/jpeg",
            "created_at": "2026-01-02 03:04:05",
            "colors": ["#112233", "#445566"],
            "path": "https://w.wallhaven.cc/full/ab/wallhaven-abc123.jpg",
            "thumbs": {
              "large": "https://th.wallhaven.cc/lg/ab/abc123.jpg",
              "original": "https://th.wallhaven.cc/orig/ab/abc123.jpg",
              "small": "https://th.wallhaven.cc/small/ab/abc123.jpg"
            }
          }],
          "meta": {"current_page": 2, "last_page": 8, "per_page": 24, "total": 185, "seed": "seed42"}
        }"##;
        let page = parse_api_page(body).expect("sample API response should parse");
        assert_eq!(page.total, 185);
        assert_eq!(page.last_page, 8);
        assert_eq!(page.seed.as_deref(), Some("seed42"));
        let item = &page.items[0];
        assert_eq!(item.name, "wallhaven-abc123.jpg");
        assert_eq!(item.id, "abc123");
        assert_eq!(item.page_url, "https://wallhaven.cc/w/abc123");
        assert_eq!(item.uploader, "tester");
        assert_eq!(item.url, "https://th.wallhaven.cc/lg/ab/abc123.jpg");
        assert_eq!(
            item.full_url,
            "https://w.wallhaven.cc/full/ab/wallhaven-abc123.jpg"
        );
        assert_eq!((item.width, item.height), (3840, 2160));
        assert_eq!(item.file_size, 1234567);
        assert_eq!(item.colors, ["#112233", "#445566"]);
    }

    #[test]
    fn parses_api_detail_with_tags_and_stats() {
        let body = r##"{
          "data": {
            "id": "abc123",
            "uploader": {"username": "tester", "group": "trusted"},
            "category": "anime",
            "purity": "sketchy",
            "ratio": "1.78",
            "size": 2048,
            "file_type": "image/png",
            "created_at": "2026-01-02 03:04:05",
            "colors": ["#abcdef"],
            "views": 9876,
            "favorites": 321,
            "source": "https://example.com/art",
            "tags": [
              {"id": 42, "name": "sci-fi"},
              {"id": 77, "name": "city"}
            ]
          }
        }"##;
        let detail = parse_api_detail(body).expect("sample detail should parse");
        assert_eq!(detail.uploader, "tester");
        assert_eq!(detail.category, "anime");
        assert_eq!(detail.views, 9876);
        assert_eq!(detail.favorites, 321);
        assert_eq!(detail.source.as_deref(), Some("https://example.com/art"));
        assert_eq!(detail.tags.len(), 2);
        assert_eq!(detail.tags[0].id, 42);
        assert_eq!(detail.tags[1].name, "city");
    }

    #[test]
    fn parses_api_wallpaper_for_direct_opening() {
        let body = r##"{
          "data": {
            "id": "abc123",
            "url": "https://wallhaven.cc/w/abc123",
            "short_url": "https://whvn.cc/abc123",
            "uploader": {"username": "tester", "group": "trusted"},
            "category": "anime",
            "purity": "sketchy",
            "dimension_x": 3840,
            "dimension_y": 2160,
            "ratio": "1.78",
            "size": 2048,
            "file_type": "image/png",
            "created_at": "2026-01-02 03:04:05",
            "colors": ["#abcdef"],
            "path": "https://w.wallhaven.cc/full/ab/wallhaven-abc123.png",
            "thumbs": {
              "large": "https://th.wallhaven.cc/lg/ab/abc123.png"
            },
            "views": 9876,
            "favorites": 321
          }
        }"##;
        let wallpaper = parse_api_wallpaper(body).expect("sample wallpaper should parse");
        assert_eq!(wallpaper.id, "abc123");
        assert_eq!(wallpaper.name, "wallhaven-abc123.png");
        assert_eq!(wallpaper.page_url, "https://wallhaven.cc/w/abc123");
        assert_eq!(wallpaper.url, "https://th.wallhaven.cc/lg/ab/abc123.png");
        assert_eq!(
            wallpaper.full_url,
            "https://w.wallhaven.cc/full/ab/wallhaven-abc123.png"
        );
        assert_eq!((wallpaper.width, wallpaper.height), (3840, 2160));
        assert_eq!(wallpaper.uploader, "tester");
    }

    #[test]
    fn extracts_wallpaper_ids_from_wallhaven_links() {
        assert_eq!(
            wallpaper_id_from_url("https://wallhaven.cc/w/abc123").as_deref(),
            Some("abc123")
        );
        assert_eq!(
            wallpaper_id_from_url("  https://www.wallhaven.cc/w/abc123/?from=share#top  ")
                .as_deref(),
            Some("abc123")
        );
        assert_eq!(
            wallpaper_id_from_url("http://wallhaven.cc/w/abc123/").as_deref(),
            Some("abc123")
        );
        assert_eq!(
            wallpaper_id_from_url("https://whvn.cc/abc123").as_deref(),
            Some("abc123")
        );
        assert_eq!(wallpaper_id_from_url("https://example.com/w/abc123"), None);
        assert_eq!(wallpaper_id_from_url("https://wallhaven.cc/w/"), None);
        assert_eq!(
            wallpaper_id_from_url("https://wallhaven.cc/w/abc-123"),
            None
        );
        assert_eq!(
            wallpaper_id_from_url("https://wallhaven.cc/w/abc123/extra"),
            None
        );
        assert_eq!(wallpaper_id_from_url("file:///w/abc123"), None);
    }

    #[test]
    fn validates_proxy_urls_before_saving() {
        assert!(validate_proxy("http://127.0.0.1:7890").is_ok());
        assert!(validate_proxy("socks5://127.0.0.1:1080").is_ok());
        assert!(validate_proxy("127.0.0.1:7890").is_err());
        assert!(validate_proxy("ftp://127.0.0.1:21").is_err());
    }

    #[test]
    #[ignore = "requires network access"]
    fn live_public_api_smoke() {
        let http = Http::new(std::env::var("WALLHAVEN_PROXY").ok());
        let query = crate::types::ListingKind::Latest.query(1);
        let page = fetch_api_page(&http, &query).expect("public search API should respond");
        assert!(!page.items.is_empty());
        let filtered = WallQuery {
            q: "cyberpunk".into(),
            categories: 111,
            purity: 110,
            sorting: "views".into(),
            order: "desc".into(),
            atleast: "3840x2160".into(),
            ratios: "16x9".into(),
            page: 1,
            ..Default::default()
        };
        let filtered_page =
            fetch_api_page(&http, &filtered).expect("filtered public search API should respond");
        assert!(!filtered_page.items.is_empty());
        let first = &page.items[0];
        assert!(!first.id.is_empty());
        assert!(!first.full_url.is_empty());
        let detail = fetch_detail(&http, &first.id).expect("public detail API should respond");
        assert_eq!(detail.id, first.id);
        let wallpaper =
            fetch_wallpaper(&http, &first.id).expect("public wallpaper API should respond");
        assert_eq!(wallpaper.id, first.id);
        assert_eq!(wallpaper.full_url, first.full_url);
        let destination =
            std::env::temp_dir().join(format!("wallhaven-live-{}.download", first.id));
        let _ = std::fs::remove_file(&destination);
        download_to(&http.client(), &first.full_url, &destination)
            .expect("public original image should download");
        assert!(std::fs::metadata(&destination)
            .map(|metadata| metadata.len() > 0)
            .unwrap_or(false));
        let _ = std::fs::remove_file(&destination);
    }
}
