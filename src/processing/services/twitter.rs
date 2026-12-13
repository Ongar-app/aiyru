//! Twitter / X: видео, GIF и фото из постов.
//!
//! Сначала спрашиваем открытый API для встраивания постов (syndication), а если он
//! ничего не дал — GraphQL сайта с гостевым токеном.

use serde_json::{json, Value};

use super::common;

const BEARER: &str = "Bearer AAAAAAAAAAAAAAAAAAAAANRILgAAAAAAnNwIzUejRCOuH5E6I8xnZz4puTs%3D1Zv7ttfk8LF81IUq16cHjhLTvJu4FA33AGWWjCpTnA";
const GRAPHQL: &str = "https://api.x.com/graphql/4Siu98E55GquhG52zHdY5w/TweetDetail";
const FEATURES: &str = r#"{"rweb_video_screen_enabled":false,"payments_enabled":false,"rweb_xchat_enabled":false,"profile_label_improvements_pcf_label_in_post_enabled":true,"rweb_tipjar_consumption_enabled":true,"verified_phone_label_enabled":false,"creator_subscriptions_tweet_preview_api_enabled":true,"responsive_web_graphql_timeline_navigation_enabled":true,"responsive_web_graphql_skip_user_profile_image_extensions_enabled":false,"premium_content_api_read_enabled":false,"communities_web_enable_tweet_community_results_fetch":true,"c9s_tweet_anatomy_moderator_badge_enabled":true,"responsive_web_grok_analyze_button_fetch_trends_enabled":false,"responsive_web_grok_analyze_post_followups_enabled":true,"responsive_web_jetfuel_frame":true,"responsive_web_grok_share_attachment_enabled":true,"articles_preview_enabled":true,"responsive_web_edit_tweet_api_enabled":true,"graphql_is_translatable_rweb_tweet_is_translatable_enabled":true,"view_counts_everywhere_api_enabled":true,"longform_notetweets_consumption_enabled":true,"responsive_web_twitter_article_tweet_consumption_enabled":true,"tweet_awards_web_tipping_enabled":false,"responsive_web_grok_show_grok_translated_post":false,"responsive_web_grok_analysis_button_from_backend":true,"creator_subscriptions_quote_tweet_preview_enabled":false,"freedom_of_speech_not_reach_fetch_enabled":true,"standardized_nudges_misinfo":true,"tweet_with_visibility_results_prefer_gql_limited_actions_policy_enabled":true,"longform_notetweets_rich_text_read_enabled":true,"longform_notetweets_inline_media_enabled":true,"responsive_web_grok_image_annotation_enabled":true,"responsive_web_grok_imagine_annotation_enabled":true,"responsive_web_grok_community_note_auto_translation_is_enabled":false,"responsive_web_enhance_cards_enabled":false}"#;

/// Число в системе счисления 36 так, как это делает JavaScript (Number.prototype.toString(36)).
fn js_to_base36(val: f64) -> String {
    const ALPHABET: &[u8] = b"0123456789abcdefghijklmnopqrstuvwxyz";
    let radix = 36.0;
    let mut integer = val.trunc();
    let mut fraction = val - integer;
    let ulp = f64::from_bits(val.to_bits() + 1) - val;
    let mut delta = (ulp / 2.0).max(f64::from_bits(1));
    let mut frac_digits: Vec<u8> = Vec::new();
    while fraction >= delta {
        delta *= radix;
        let x = fraction * radix;
        let digit = x.trunc();
        fraction = x - digit;
        frac_digits.push(digit as u8);
        let needs_rounding = fraction > 0.5 || (fraction == 0.5 && (digit as u8) & 1 == 1);
        if needs_rounding && fraction + delta > 1.0 {
            loop {
                match frac_digits.last_mut() {
                    Some(d) if *d + 1 < 36 => {
                        *d += 1;
                        break;
                    }
                    Some(_) => {
                        frac_digits.pop();
                    }
                    None => {
                        integer += 1.0;
                        break;
                    }
                }
            }
            break;
        }
    }
    let mut int = integer as u64;
    let mut int_digits = Vec::new();
    loop {
        int_digits.push(ALPHABET[(int % 36) as usize]);
        int /= 36;
        if int == 0 {
            break;
        }
    }
    int_digits.reverse();
    let mut s = String::from_utf8(int_digits).unwrap_or_default();
    if !frac_digits.is_empty() {
        s.push('.');
        s.extend(frac_digits.iter().map(|d| ALPHABET[*d as usize] as char));
    }
    s
}

fn syndication_token(id: &str) -> String {
    let n: f64 = id.parse().unwrap_or(0.0);
    js_to_base36((n / 1e15) * std::f64::consts::PI).replace(['0', '.'], "")
}

/// Лучшее mp4 из вариантов видео.
fn best_mp4(variants: &Value) -> Option<String> {
    let v = variants
        .as_array()?
        .iter()
        .filter(|v| v["content_type"] == "video/mp4")
        .max_by_key(|v| v["bitrate"].as_u64().unwrap_or(0))?;
    let mut u = reqwest::Url::parse(v["url"].as_str()?).ok()?;
    let rest: Vec<(String, String)> = u.query_pairs().filter(|(k, _)| k != "tag").map(|(k, v)| (k.into_owned(), v.into_owned())).collect();
    if rest.is_empty() {
        u.set_query(None);
    } else {
        u.query_pairs_mut().clear().extend_pairs(rest);
    }
    Some(u.to_string())
}

async fn syndication(http: &reqwest::Client, id: &str) -> Option<Vec<Value>> {
    let resp = http
        .get("https://cdn.syndication.twimg.com/tweet-result")
        .query(&[("id", id), ("token", syndication_token(id).as_str())])
        .send()
        .await;
    let resp = match resp {
        Ok(r) => r,
        Err(e) => {
            tracing::warn!("twitter {} [syndication]: запрос не прошёл: {}", id, e);
            return None;
        }
    };
    let status = resp.status();
    let text = resp.text().await.unwrap_or_default();
    let body: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
    let media = body["mediaDetails"].as_array().cloned().filter(|m| !m.is_empty());
    match &media {
        Some(m) => tracing::info!("twitter {} [syndication]: HTTP {}, файлов: {}", id, status, m.len()),
        None => tracing::info!("twitter {} [syndication]: HTTP {}, файлов нет: {}", id, status, common::snippet(&text)),
    }
    media
}

async fn graphql(http: &reqwest::Client, id: &str) -> Result<Vec<Value>, &'static str> {
    let token: Value = match http
        .post("https://api.x.com/1.1/guest/activate.json")
        .header("Authorization", BEARER)
        .send()
        .await
    {
        Ok(r) => r.json().await.unwrap_or(Value::Null),
        Err(e) => {
            tracing::warn!("twitter {} [GraphQL]: гостевой токен не получен: {}", id, e);
            return Err("fetch.critical");
        }
    };
    let Some(guest) = token["guest_token"].as_str() else {
        tracing::warn!("twitter {} [GraphQL]: гостевой токен не выдан: {}", id, common::snippet(&token.to_string()));
        return Err("fetch.fail");
    };
    let variables = json!({
        "focalTweetId": id, "with_rux_injections": false, "rankingMode": "Relevance",
        "includePromotedContent": true, "withCommunity": true,
        "withQuickPromoteEligibilityTweetFields": true, "withBirdwatchNotes": true, "withVoice": true
    })
    .to_string();
    let resp = http
        .get(GRAPHQL)
        .query(&[
            ("variables", variables.as_str()),
            ("features", FEATURES),
            ("fieldToggles", r#"{"withArticleRichContentState":true,"withArticlePlainText":false,"withGrokAnalyze":false,"withDisallowedReplyControls":false}"#),
        ])
        .header("Authorization", BEARER)
        .header("x-guest-token", guest)
        .header("x-twitter-client-language", "en")
        .header("x-twitter-active-user", "yes")
        .header("Cookie", format!("guest_id=v1%3A{}", guest))
        .send()
        .await
        .map_err(|_| "fetch.critical")?;
    let status = resp.status();
    let text = resp.text().await.unwrap_or_default();
    let body: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
    let entry = body["data"]["threaded_conversation_with_injections_v2"]["instructions"]
        .as_array()
        .and_then(|l| l.iter().find(|i| i["type"] == "TimelineAddEntries"))
        .and_then(|i| i["entries"].as_array())
        .and_then(|l| l.iter().find(|e| e["entryId"] == format!("tweet-{}", id)))
        .map(|e| e["content"]["itemContent"]["tweet_results"]["result"].clone())
        .unwrap_or(Value::Null);
    let typename = entry["__typename"].as_str().unwrap_or("");
    tracing::info!("twitter {} [GraphQL]: HTTP {}, тип поста: {}", id, status, if typename.is_empty() { "нет" } else { typename });
    match typename {
        "Tweet" | "TweetWithVisibilityResults" => {}
        "TweetUnavailable" | "TweetTombstone" => {
            let reason = entry["result"]["reason"].as_str().unwrap_or("");
            return Err(match reason {
                "Protected" => "content.post.private",
                "NsfwLoggedOut" => "content.post.age",
                _ => "content.post.unavailable",
            });
        }
        "" => return Err("fetch.empty"),
        _ => return Err("content.post.unavailable"),
    }
    let tweet = if typename == "TweetWithVisibilityResults" { &entry["tweet"] } else { &entry };
    let legacy = &tweet["legacy"];
    let media = legacy["retweeted_status_result"]["result"]["legacy"]["extended_entities"]["media"]
        .as_array()
        .or_else(|| legacy["extended_entities"]["media"].as_array())
        .cloned()
        .unwrap_or_default();
    if media.is_empty() {
        Err("fetch.empty")
    } else {
        Ok(media)
    }
}

pub async fn twitter_handler(id: &str, index: Option<usize>, is_audio_only: bool) -> Value {
    let http = match common::client(common::BROWSER_USER_AGENT) {
        Ok(c) => c,
        Err(_) => return json!({ "error": "fetch.critical" }),
    };
    let mut media = match syndication(&http, id).await {
        Some(m) => m,
        None => match graphql(&http, id).await {
            Ok(m) => m,
            Err(code) => return json!({ "error": code }),
        },
    };
    // Ссылка вида /video/2 или /photo/2: только этот файл.
    if let Some(i) = index.filter(|i| *i >= 1 && *i <= media.len()) {
        media = vec![media[i - 1].clone()];
    }

    let files: Vec<(String, String, String)> = media
        .iter()
        .enumerate()
        .filter_map(|(i, m)| {
            let name = if media.len() == 1 { format!("twitter_{}", id) } else { format!("twitter_{}_{}", id, i + 1) };
            match m["type"].as_str()? {
                "photo" => {
                    let u = m["media_url_https"].as_str()?;
                    let ext = u.rsplit('.').next().unwrap_or("jpg");
                    Some(("photo".into(), format!("{}?name=4096x4096", u), format!("{}.{}", name, ext)))
                }
                _ => best_mp4(&m["video_info"]["variants"]).map(|u| ("video".into(), u, format!("{}.mp4", name))),
            }
        })
        .collect();
    tracing::info!("twitter {}: файлов {} ({})", id, files.len(), files.iter().map(|f| f.0.as_str()).collect::<Vec<_>>().join(", "));

    if is_audio_only {
        return match files.iter().find(|f| f.0 == "video") {
            Some((_, u, name)) => json!({ "urls": u, "filename": name, "audioFilename": format!("twitter_{}_audio", id) }),
            None => json!({ "error": "content.no_audio" }),
        };
    }
    match files.len() {
        0 => json!({ "error": "fetch.empty" }),
        1 => {
            let (kind, u, name) = &files[0];
            json!({ "urls": u, "filename": name, "isPhoto": kind == "photo", "audioFilename": format!("twitter_{}_audio", id) })
        }
        _ => json!({ "picker": files.iter().map(|(k, u, n)| json!({ "type": k, "url": u, "filename": n })).collect::<Vec<_>>() }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base36_matches_javascript() {
        // Значения проверены в Node.js: (x).toString(36)
        assert_eq!(js_to_base36(35.0), "z");
        assert_eq!(js_to_base36(36.5), "10.i");
        assert_eq!(js_to_base36(0.5), "0.i");
        assert_eq!(syndication_token("1580661436132757506"), "3txslhgbjje");
        assert_eq!(syndication_token("1866548458491846706"), "4ivxnnulj16");
        assert_eq!(syndication_token("20"), "6dq1a2xwd93");
    }
}
