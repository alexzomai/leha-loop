//! Herdr app layout: the herdr-app document in herdr-core (doc.get/doc.set with a version).
//! SPEC: terminals in a row separated by commas, rows separated by '/', e.g. "t33,t32/t10".
//! Backs up to <state>/layout-backups/ before every write (the last 20 are kept).
use crate::bail;
use crate::config::Ctx;
use crate::util::*;
use serde_json::{Value, json};

fn rpc(method: &str, params: Value) -> Res<Value> {
    let req = format!("{}\n", json!({"jsonrpc": "2.0", "id": 1, "method": method, "params": params}));
    let o = exec(&["hc", "connect"], None, Some(&req)).map_err(|_| fail("layout: hc not found"))?;
    o.out.trim().lines().last().and_then(|l| serde_json::from_str(l).ok()).ok_or_else(|| fail(format!("layout: no answer from hc connect ({method})")))
}
fn doc() -> Res<Value> {
    let r = rpc("doc.get", json!({"name": "herdr-app"}))?;
    if r.get("result").is_none() {
        bail!("layout: doc.get failed: {}", r["error"]);
    }
    Ok(r["result"].clone())
}
fn backup(ctx: &Ctx, d: &Value) {
    let dir = ctx.state.join("layout-backups");
    if std::fs::create_dir_all(&dir).is_err() {
        return;
    }
    let _ = std::fs::write(dir.join(format!("{}-{}.json", date("+%Y%m%d-%H%M%S"), hex(2))), d.to_string());
    let mut old: Vec<_> = std::fs::read_dir(&dir).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "json")).collect();
    old.sort();
    for f in old.iter().rev().skip(20) {
        let _ = std::fs::remove_file(f);
    }
}
fn nid(prefix: &str) -> String {
    format!("{prefix}{}", hex(16))
}
fn block(t: &str) -> Value {
    json!({"content": {"terminal": t}, "id": nid("p"), "type": "block"})
}
fn tree(spec: &str, tid: &str) -> Value {
    let rows: Vec<Vec<&str>> = spec.split('/').map(|r| r.split(',').collect()).collect();
    if rows.len() == 1 {
        return json!({"children": rows[0].iter().map(|t| block(t)).collect::<Vec<_>>(), "id": tid, "type": "row"});
    }
    let col: Vec<Value> = rows
        .iter()
        .map(|r| if r.len() == 1 { block(r[0]) } else { json!({"children": r.iter().map(|t| block(t)).collect::<Vec<_>>(), "id": nid("s"), "type": "row"}) })
        .collect();
    json!({"children": [{"children": col, "id": nid("s"), "type": "column"}], "id": tid, "type": "row"})
}
fn terms(x: &Value, acc: &mut Vec<String>) {
    match x {
        Value::Object(o) => {
            if let Some(t) = o.get("content").and_then(|c| c.get("terminal")).and_then(|t| t.as_str()) {
                acc.push(t.to_string());
            }
            o.values().for_each(|y| terms(y, acc));
        }
        Value::Array(a) => a.iter().for_each(|y| terms(y, acc)),
        _ => {}
    }
}
/// Apply a change with optimistic versioning. The change returns None to leave the layout alone.
fn edit(ctx: &Ctx, mut change: impl FnMut(&mut Value) -> Res<Option<String>>) -> Res<Option<String>> {
    let mut last = Value::Null;
    for _ in 0..5 {
        let d = doc()?;
        let mut v = d["value"].clone();
        let Some(res) = change(&mut v)? else { return Ok(None) };
        backup(ctx, &d);
        let r = rpc("doc.set", json!({"name": "herdr-app", "value": v, "version": d["version"]}))?;
        if r.get("result").is_some() {
            return Ok(Some(res));
        }
        last = r["error"].clone();
    }
    bail!("layout: doc.set failed: {last}")
}
fn space<'a>(v: &'a mut Value, sid: &str) -> Res<&'a mut Value> {
    v["spaces"].as_array_mut().and_then(|a| a.iter_mut().find(|s| s["id"] == sid)).ok_or_else(|| fail(format!("no such space: {sid}")))
}

pub fn show_all() -> Res<String> {
    let d = doc()?;
    let mut out = String::new();
    for s in d["value"]["spaces"].as_array().into_iter().flatten() {
        let or_dash = |k: &str| s[k].as_str().filter(|x| !x.is_empty()).unwrap_or("-").to_string();
        out += &format!("{} {} {}\n", text(s, "id"), or_dash("name"), or_dash("folder"));
        for t in s["tabs"].as_array().into_iter().flatten() {
            let mut acc = vec![];
            terms(&t["root"], &mut acc);
            out += &format!("    {} {} {}\n", text(t, "id"), text(t, "name"), acc.join(" "));
        }
    }
    Ok(out)
}
pub fn find_tab(sid: &str, name: &str) -> Res<Option<String>> {
    let mut v = doc()?["value"].clone();
    Ok(space(&mut v, sid)?["tabs"].as_array().into_iter().flatten().find(|t| t["name"] == name).map(|t| text(t, "id")))
}
/// The tab's id; an existing tab with that name is left alone.
pub fn add_tab(ctx: &Ctx, sid: &str, name: &str, spec: &str) -> Res<String> {
    let mut existing = None;
    let made = edit(ctx, |v| {
        let s = space(v, sid)?;
        if let Some(t) = s["tabs"].as_array().into_iter().flatten().find(|t| t["name"] == name) {
            existing = Some(text(t, "id"));
            return Ok(None);
        }
        let tid = nid("tb");
        s["tabs"].as_array_mut().ok_or_else(|| fail("layout: space has no tabs"))?.push(json!({"id": tid, "name": name, "root": tree(spec, &tid)}));
        Ok(Some(tid))
    })?;
    Ok(made.or(existing).unwrap_or_default())
}
/// A new space for a worktree folder: (space id, tab id).
pub fn add_space(ctx: &Ctx, folder: &str, tab: &str, spec: &str) -> Res<(String, String)> {
    let r = edit(ctx, |v| {
        let (sid, tid) = (nid("spd"), nid("tb"));
        v["spaces"].as_array_mut().ok_or_else(|| fail("layout: no spaces"))?.push(json!({"folder": folder, "id": sid, "name": "", "tabs": [{"id": tid, "name": tab, "root": tree(spec, &tid)}]}));
        Ok(Some(format!("{sid} {tid}")))
    })?
    .unwrap_or_default();
    let mut it = r.split(' ');
    Ok((it.next().unwrap_or("").to_string(), it.next().unwrap_or("").to_string()))
}
pub fn rm_folder(ctx: &Ctx, folder: &str) -> Res<bool> {
    Ok(edit(ctx, |v| {
        let spaces = v["spaces"].as_array_mut().ok_or_else(|| fail("layout: no spaces"))?;
        let n = spaces.len();
        spaces.retain(|s| s["folder"] != folder);
        Ok((n != spaces.len()).then(|| "ok".to_string()))
    })?
    .is_some())
}
/// Replace a terminal in place.
pub fn swap(ctx: &Ctx, old: &str, new: &str) -> Res<bool> {
    fn walk(x: &mut Value, old: &str, new: &str, hit: &mut bool) {
        match x {
            Value::Object(o) => {
                if let Some(c) = o.get_mut("content").filter(|c| c["terminal"] == old) {
                    c["terminal"] = json!(new);
                    *hit = true;
                }
                o.values_mut().for_each(|y| walk(y, old, new, hit));
            }
            Value::Array(a) => a.iter_mut().for_each(|y| walk(y, old, new, hit)),
            _ => {}
        }
    }
    Ok(edit(ctx, |v| {
        let mut hit = false;
        walk(v, old, new, &mut hit);
        Ok(hit.then(|| "ok".to_string()))
    })?
    .is_some())
}
/// Put terminal `new` in a pane right of `old`.
pub fn add_right(ctx: &Ctx, old: &str, new: &str) -> Res<bool> {
    fn walk(x: &mut Value, old: &str, new: &Value) -> bool {
        match x {
            Value::Object(o) => {
                let row = o.get("type").is_some_and(|t| t == "row");
                if let Some(kids) = o.get_mut("children").and_then(|k| k.as_array_mut())
                    && let Some(i) = kids.iter().position(|c| c["content"]["terminal"] == old) {
                        if row {
                            kids.insert(i + 1, new.clone());
                        } else {
                            kids[i] = json!({"children": [kids[i].clone(), new.clone()], "id": nid("s"), "type": "row"});
                        }
                        return true;
                    }
                o.values_mut().any(|y| walk(y, old, new))
            }
            Value::Array(a) => a.iter_mut().any(|y| walk(y, old, new)),
            _ => false,
        }
    }
    Ok(edit(ctx, |v| Ok(walk(v, old, &block(new)).then(|| "ok".to_string())))?.is_some())
}

pub fn main(ctx: &Ctx, a: &[String]) -> Res<i32> {
    let arg = |i: usize| a.get(i).map(|s| s.as_str()).ok_or_else(|| fail("usage: leha-loop layout show | find-tab SPACE NAME | add-tab SPACE NAME SPEC | add-space FOLDER TAB SPEC | rm-folder PATH | swap OLD NEW | add-right OLD NEW"));
    match arg(0)? {
        "show" => print!("{}", show_all()?),
        "find-tab" => {
            if let Some(t) = find_tab(arg(1)?, arg(2)?)? {
                println!("{t}");
            }
        }
        "add-tab" => println!("{}", add_tab(ctx, arg(1)?, arg(2)?, arg(3)?)?),
        "add-space" => {
            let (s, t) = add_space(ctx, arg(1)?, arg(2)?, arg(3)?)?;
            println!("{s} {t}");
        }
        "rm-folder" => println!("{}", if rm_folder(ctx, arg(1)?)? { "ok" } else { "no such space" }),
        "swap" => println!("{}", if swap(ctx, arg(1)?, arg(2)?)? { "ok".to_string() } else { format!("terminal {} not found in the layout", arg(1)?) }),
        "add-right" => println!("{}", if add_right(ctx, arg(1)?, arg(2)?)? { "ok".to_string() } else { format!("terminal {} not found in the layout", arg(1)?) }),
        _ => {
            arg(99)?;
        }
    }
    Ok(0)
}
