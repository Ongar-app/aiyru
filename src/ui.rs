pub fn get_html_interface(version: &str, api_url: &str, services: &[String]) -> String {
    let services_html = services
        .iter()
        .map(|s| format!(r#"<li>{}</li>"#, s))
        .collect::<Vec<_>>()
        .join("\n");

    format!(
        r#"<!DOCTYPE html>
<html lang="ru">
<head>
    <meta charset="UTF-8">
    <title>Aiyru Cabinet</title>
    <style>
        body {{ font-family: sans-serif; background: #f5f7fa; margin: 0; }}
        .header {{ background: #1e3a5f; color: white; padding: 15px 30px; display: flex; justify-content: space-between; align-items: center; }}
        .header-title {{ font-size: 20px; font-weight: 600; }}
        .container {{ max-width: 1400px; margin: 0 auto; padding: 30px; }}
        .page-title {{ font-size: 28px; color: #1e3a5f; }}
        .services {{ background: white; padding: 20px; border-radius: 8px; margin-top: 20px; }}
        ul {{ columns: 3; }}
    </style>
</head>
<body>
    <div class="header">
        <div class="header-title">Aiyru Cabinet</div>
        <div id="time">00:00</div>
    </div>
    <div class="container">
        <h1 class="page-title">Aiyru Media Downloader</h1>
        <p>Версия: {version}</p>
        <p>URL: {api_url}</p>
        <div class="services">
            <h2>Поддерживаемые сервисы ({count})</h2>
            <ul>{services_html}</ul>
        </div>
    </div>
    <script>
        function updateTime() {{
            const now = new Date();
            const h = String(now.getHours()).padStart(2, '0');
            const m = String(now.getMinutes()).padStart(2, '0');
            document.getElementById('time').textContent = `${{h}}:${{m}}`;
        }}
        updateTime();
        setInterval(updateTime, 1000);
    </script>
</body>
</html>"#,
        version = version,
        api_url = api_url,
        services_html = services_html,
        count = services.len()
    )
}