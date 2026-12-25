use laravel::auth::Authenticated;
use laravel::db;
use laravel::http::Download;
use laravel::inertia::{self, Page, props};
use laravel::prelude::Query;
use lopdf::{
    Document, Object, Stream,
    content::{Content, Operation},
    dictionary,
};
use serde::Serialize;

use crate::models::UserRh;

#[derive(Clone, Serialize)]
struct Person {
    name: String,
    position: String,
    role: String,
    division: String,
    tenure: String,
}

pub(super) fn division(raw: &str) -> String {
    let normalized = raw.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
    match normalized.as_str() {
        "medis" | "medical" | "devisi medis" | "divisi medis" | "division medis" => "Medis".into(),
        "executive" | "devisi executive" | "divisi executive" | "division executive" => "Executive".into(),
        "secretary" | "sekertaris" | "sekretaris" | "devisi sekertaris" | "divisi sekertaris"
        | "division secretary" => "Secretary".into(),
        "human capital" | "devisi human capital" | "divisi human capital" | "division human capital" => {
            "Human Capital".into()
        }
        "human resource" | "devisi human resource" | "divisi human resource" | "division human resource" => {
            "Human Resource".into()
        }
        "disciplinary committee"
        | "discipline committee"
        | "disiplin committee"
        | "disiplin committe"
        | "deivisi disiplin committe"
        | "devisi disiplin committe"
        | "divisi disiplin committe"
        | "division disciplinary committee" => "Disciplinary Committee".into(),
        "general affair" | "devisi general affair" | "divisi general affair" | "division general affair" => {
            "General Affair".into()
        }
        "medical affair"
        | "devisi medical affair"
        | "divisi medical affair"
        | "division medical affair"
        | "specialist medical authority"
        | "devisi specialist medical authority"
        | "divisi specialist medical authority"
        | "division specialist medical authority" => "Medical Affair".into(),
        "forensic" | "forensik" | "devisi forensic" | "divisi forensic" | "division forensic" => "Forensic".into(),
        _ => raw.trim().to_owned(),
    }
}
fn position_label(raw: &str) -> String {
    match raw
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
        .as_str()
    {
        "trainee" | "training" => "Trainee".into(),
        "paramedic" => "Paramedic".into(),
        "(co.ast)" | "(co. ast)" | "co.ast" | "co. ast" | "co asst" | "co. asst" | "co-ass" | "co_asst" | "coasst" => {
            "Co. Asst".into()
        }
        "dokter umum" | "dr umum" | "general practitioner" | "general_practitioner" | "gp" => "Dokter Umum".into(),
        "dokter spesialis" | "dr spesialis" | "specialist" | "specialist doctor" => "Dokter Spesialis".into(),
        "" => "-".into(),
        _ => raw.trim().to_owned(),
    }
}

fn role(raw: &str) -> Option<(i32, String)> {
    match raw
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
        .as_str()
    {
        "director" => Some((1, "Director".into())),
        "vice director" => Some((2, "Vice Director".into())),
        "manager" | "head manager" => Some((3, "Head Manager".into())),
        "lead manager" => Some((4, "Lead Manager".into())),
        "staff manager" | "assistant manager" | "assisten manager" => Some((5, "Assisten Manager".into())),
        "probation manager" | "probation_manager" => Some((6, "Probation Manager".into())),
        _ => None,
    }
}
async fn people() -> laravel::Result<Vec<Person>> {
    let rows = db::query!(
        r#"SELECT full_name,position,role,division,
      CASE WHEN tanggal_masuk IS NULL OR elapsed < interval '0 seconds' THEN '-'
        WHEN extract(year FROM duration)*12 + extract(month FROM duration) >= 1
          THEN (extract(year FROM duration)*12 + extract(month FROM duration))::int::text || ' bulan'
        WHEN extract(day FROM elapsed) >= 1 THEN extract(day FROM elapsed)::int::text || ' hari'
        ELSE extract(hour FROM elapsed)::int::text || ' jam' END AS tenure
      FROM user_rh
      CROSS JOIN LATERAL (SELECT
        age(CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta', tanggal_masuk::timestamp) AS duration,
        (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta') - tanggal_masuk::timestamp AS elapsed
      ) clock
      WHERE is_active=1 AND role IS NOT NULL AND role<>'' AND id<>5
        AND lower(trim(full_name)) NOT IN ('admin','programmer alta','programmer roxwood')
      ORDER BY full_name"#
    )
    .select()
    .await?;
    let mut items = Vec::new();
    for row in rows {
        let name: String = row.try_get("full_name")?;
        let raw_role: String = row.try_get("role")?;
        let div = division(&row.try_get::<Option<String>>("division")?.unwrap_or_default());
        let Some((rank, role)) = role(&raw_role) else {
            continue;
        };
        if div.is_empty() || div == "Medis" {
            continue;
        }
        let tenure: String = row.try_get("tenure")?;
        items.push((
            rank,
            Person {
                name,
                position: position_label(&row.try_get::<Option<String>>("position")?.unwrap_or_default()),
                role,
                division: div,
                tenure,
            },
        ));
    }
    items.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.name.cmp(&b.1.name)));
    Ok(items.into_iter().map(|(_, p)| p).collect())
}
pub async fn index(Authenticated(_): Authenticated<UserRh>) -> laravel::Result<Page> {
    let people = people().await?;
    Ok(inertia::render("OrganizationStructure", props! { people }))
}

#[laravel::query]
pub struct PdfOptions {
    #[validate(one_of("landscape", "portrait"))]
    orientation: Option<String>,
    preview: Option<u8>,
}

pub async fn pdf(
    Authenticated(_): Authenticated<UserRh>,
    Query(options): Query<PdfOptions>,
) -> laravel::Result<Download> {
    let people = people().await?;
    let landscape = options.orientation.as_deref() != Some("portrait");
    let (width, height) = if landscape { (842, 595) } else { (595, 842) };
    let posters = if landscape {
        vec![landscape_poster(&people)]
    } else {
        portrait_posters(&people)
    };
    let mut doc = Document::with_version("1.5");
    let pages_id = doc.new_object_id();
    let font = doc.add_object(dictionary! { "Type"=>"Font", "Subtype"=>"Type1", "BaseFont"=>"Helvetica" });
    let bold = doc.add_object(dictionary! { "Type"=>"Font", "Subtype"=>"Type1", "BaseFont"=>"Helvetica-Bold" });
    let resources = doc.add_object(dictionary! { "Font"=>dictionary! { "F1"=>font, "F2"=>bold } });
    let mut pages = Vec::new();
    for poster in posters {
        let scale = ((width as f32 - 28.0) / poster.width).min((height as f32 - 28.0) / poster.height);
        let mut operations = vec![
            Operation::new("q", vec![]),
            Operation::new(
                "cm",
                vec![
                    scale.into(),
                    0.into(),
                    0.into(),
                    scale.into(),
                    ((width as f32 - poster.width * scale) / 2.0).into(),
                    (height as f32 - 14.0).into(),
                ],
            ),
        ];
        operations.extend(poster.operations);
        operations.push(Operation::new("Q", vec![]));
        let Ok(bytes) = (Content { operations }).encode() else {
            laravel::abort!(500);
        };
        let content = doc.add_object(Stream::new(dictionary! {}, bytes));
        let page = doc.add_object(dictionary! {"Type"=>"Page","Parent"=>pages_id,"Contents"=>content});
        pages.push(Object::from(page));
    }
    doc.objects.insert(
        pages_id,
        Object::Dictionary(dictionary! {
            "Type"=>"Pages","Count"=>pages.len() as i64,"Kids"=>pages,
            "Resources"=>resources,"MediaBox"=>vec![0.into(),0.into(),width.into(),height.into()]
        }),
    );
    let catalog = doc.add_object(dictionary! {"Type"=>"Catalog","Pages"=>pages_id});
    doc.trailer.set("Root", catalog);
    let mut bytes = Vec::new();
    if doc.save_to(&mut bytes).is_err() {
        laravel::abort!(500);
    }
    let response = Download::new("struktur-organisasi.pdf", bytes);
    if options.preview == Some(1) {
        Ok(response.with_header("content-disposition", "inline; filename=\"struktur-organisasi.pdf\""))
    } else {
        Ok(response)
    }
}

struct Poster {
    width: f32,
    height: f32,
    operations: Vec<Operation>,
}

impl Poster {
    fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, color: [f32; 3]) {
        self.operations.extend([
            Operation::new(
                "rg",
                color.into_iter().map(|value| Object::Real(value as f64)).collect(),
            ),
            Operation::new("RG", vec![0.16.into(), 0.16.into(), 0.16.into()]),
            Operation::new("w", vec![0.7.into()]),
            Operation::new("re", vec![x.into(), (-y - h).into(), w.into(), h.into()]),
            Operation::new("B", vec![]),
        ]);
    }

    fn text(&mut self, x: f32, y: f32, size: f32, text: &str, bold: bool, white: bool) {
        let text: String = text.chars().map(|c| if c.is_ascii() { c } else { '?' }).collect();
        let color = if white { 1.0 } else { 0.08 };
        self.operations.extend([
            Operation::new(
                "rg",
                vec![Object::Real(color), Object::Real(color), Object::Real(color)],
            ),
            Operation::new("BT", vec![]),
            Operation::new("Tf", vec![if bold { "F2".into() } else { "F1".into() }, size.into()]),
            Operation::new("Td", vec![x.into(), (-y).into()]),
            Operation::new("Tj", vec![Object::string_literal(text)]),
            Operation::new("ET", vec![]),
        ]);
    }

    fn line(&mut self, x: f32, y: f32, x2: f32, y2: f32) {
        self.operations.extend([
            Operation::new("RG", vec![0.16.into(), 0.16.into(), 0.16.into()]),
            Operation::new("w", vec![1.2.into()]),
            Operation::new("m", vec![x.into(), (-y).into()]),
            Operation::new("l", vec![x2.into(), (-y2).into()]),
            Operation::new("S", vec![]),
        ]);
    }

    fn box_height(width: f32, people: &[&Person]) -> f32 {
        let chars = ((width - 38.0) / 6.0).max(8.0) as usize;
        23.0 + if people.is_empty() {
            35.0
        } else {
            people
                .iter()
                .map(|p| {
                    15.0 + 12.0 * wrap_lines(&p.name, chars).len() as f32
                        + 10.0 * wrap_lines(&p.position, chars).len() as f32
                })
                .sum::<f32>()
        } + 4.0
    }

    fn group(&mut self, x: f32, y: f32, width: f32, title: &str, people: &[&Person]) -> f32 {
        let height = Self::box_height(width, people);
        self.rect(x, y, width, height, [215.0 / 255.0, 25.0 / 255.0, 32.0 / 255.0]);
        self.text(x + 7.0, y + 15.0, 11.0, &title.to_uppercase(), true, true);
        let chars = ((width - 38.0) / 6.0).max(8.0) as usize;
        let mut cursor = y + 22.0;
        if people.is_empty() {
            self.rect(x + 4.0, cursor, width - 8.0, 32.0, [1.0, 1.0, 1.0]);
            self.text(x + 9.0, cursor + 14.0, 10.0, "Belum Ada", true, false);
            self.text(
                x + 9.0,
                cursor + 25.0,
                9.0,
                "Manager aktif belum tersedia",
                false,
                false,
            );
        }
        for person in people {
            let names = wrap_lines(&person.name, chars);
            let positions = wrap_lines(&person.position, chars);
            let card_h = 12.0 + names.len() as f32 * 12.0 + positions.len() as f32 * 10.0;
            self.rect(x + 4.0, cursor, width - 8.0, card_h, [1.0, 1.0, 1.0]);
            self.rect(
                x + 8.0,
                cursor + 5.0,
                22.0,
                22.0,
                [139.0 / 255.0, 27.0 / 255.0, 27.0 / 255.0],
            );
            let initials: String = person
                .name
                .split_whitespace()
                .filter_map(|s| s.chars().next())
                .take(2)
                .collect();
            self.text(x + 11.0, cursor + 19.0, 9.0, &initials.to_uppercase(), true, true);
            let mut line_y = cursor + 13.0;
            for name in names {
                self.text(x + 34.0, line_y, 10.0, &name, true, false);
                line_y += 12.0;
            }
            for position in positions {
                self.text(x + 34.0, line_y, 9.0, &position, false, false);
                line_y += 10.0;
            }
            cursor += card_h + 3.0;
        }
        height
    }
}

fn wrap_lines(text: &str, max: usize) -> Vec<String> {
    let mut lines = Vec::new();
    let mut line = String::new();
    for word in text.split_whitespace() {
        if !line.is_empty() && line.chars().count() + 1 + word.chars().count() > max {
            lines.push(std::mem::take(&mut line));
        }
        let chars: Vec<char> = word.chars().collect();
        for chunk in chars.chunks(max) {
            if !line.is_empty() {
                line.push(' ');
            }
            line.extend(chunk);
            if line.chars().count() >= max {
                lines.push(std::mem::take(&mut line));
            }
        }
    }
    if !line.is_empty() {
        lines.push(line);
    }
    if lines.is_empty() {
        lines.push("-".into());
    }
    lines
}

fn portrait_posters(people: &[Person]) -> Vec<Poster> {
    let width = 700.0;
    let mut first = Poster {
        width,
        height: 0.0,
        operations: Vec::new(),
    };
    first.text(
        268.0,
        15.0,
        13.0,
        &format!("{} HOSPITAL", crate::http::unit_scope::hospital_name().to_uppercase()),
        true,
        false,
    );
    first.text(222.0, 35.0, 18.0, "ORGANIZATIONAL STRUCTURE", true, false);
    let collect = |division: &str, role: Option<&str>| -> Vec<&Person> {
        people
            .iter()
            .filter(|p| p.division == division && role.is_none_or(|r| p.role == r))
            .collect()
    };
    let directors = collect("Executive", Some("Director"));
    let deputies = collect("Executive", Some("Vice Director"));
    let ceo = if directors.is_empty() { &deputies } else { &directors };
    let secretary = collect("Secretary", None);
    let mut y = 47.0;
    for (title, group, w) in [
        ("Chief Executive Officer", ceo.as_slice(), 250.0),
        ("Director", directors.as_slice(), 210.0),
        ("Deputy Director", deputies.as_slice(), 210.0),
        ("Secretary", secretary.as_slice(), 190.0),
    ] {
        first.line(width / 2.0, y - 7.0, width / 2.0, y);
        y += first.group((width - w) / 2.0, y, w, title, group) + 7.0;
    }
    y += 5.0;
    y += department_column(
        &mut first,
        people,
        y,
        "Human Capital",
        &["Human Resource", "Disciplinary Committee"],
    ) + 12.0;
    y += department_column(&mut first, people, y, "General Affair", &[]);
    first.height = y + 4.0;
    let mut second = Poster {
        width,
        height: 0.0,
        operations: Vec::new(),
    };
    second.height = department_column(&mut second, people, 12.0, "Medical Affair", &["Forensic"]) + 16.0;
    vec![first, second]
}

fn department_column(poster: &mut Poster, people: &[Person], y: f32, title: &str, children: &[&str]) -> f32 {
    let width = poster.width;
    let group: Vec<_> = people.iter().filter(|p| p.division == title).collect();
    let mut height = poster.group(0.0, y, width, title, &group);
    if children.is_empty() {
        return height;
    }
    let gap = 8.0;
    let child_width = (width - gap * (children.len() - 1) as f32) / children.len() as f32;
    let mut child_height: f32 = 0.0;
    for (index, child) in children.iter().enumerate() {
        let group: Vec<_> = people.iter().filter(|p| p.division == *child).collect();
        child_height = child_height.max(poster.group(
            index as f32 * (child_width + gap),
            y + height + 8.0,
            child_width,
            child,
            &group,
        ));
    }
    height += 8.0 + child_height;
    height
}

const POSTER_MM: f32 = 1000.0 / 297.0;

impl Poster {
    fn source_box_height(people: &[&Person], large: bool) -> f32 {
        let title = if large { 5.0 } else { 4.2 };
        let card = if large { 10.4 } else { 8.2 };
        (title + people.len().max(1) as f32 * (card + 0.8) + 1.2) * POSTER_MM
    }

    fn source_box(&mut self, x: f32, y: f32, width: f32, title: &str, people: &[&Person], large: bool) -> f32 {
        let height = Self::source_box_height(people, large);
        let mm = |value: f32| value * POSTER_MM;
        self.rect(x, y, width, height, [215.0 / 255.0, 25.0 / 255.0, 32.0 / 255.0]);
        self.text(
            x + mm(1.2),
            y + mm(3.1),
            if large { 8.0 } else { 7.0 },
            &title.to_uppercase(),
            true,
            true,
        );
        let card_height = mm(if large { 10.4 } else { 8.2 });
        let avatar = mm(if large { 8.4 } else { 6.8 });
        let mut cursor = y + mm(if large { 4.9 } else { 4.2 });
        let fallback = Person {
            name: "Belum Ada".into(),
            position: "Manager aktif belum tersedia".into(),
            role: String::new(),
            division: String::new(),
            tenure: String::new(),
        };
        let cards = if people.is_empty() {
            vec![&fallback]
        } else {
            people.to_vec()
        };
        for person in cards {
            let card_x = x + mm(0.9);
            let card_w = width - mm(1.8);
            self.rect(card_x, cursor, card_w, card_height, [1.0, 1.0, 1.0]);
            let avatar_x = card_x + mm(1.0);
            let avatar_y = cursor + (card_height - avatar) / 2.0;
            self.rect(
                avatar_x,
                avatar_y,
                avatar,
                avatar,
                [139.0 / 255.0, 27.0 / 255.0, 27.0 / 255.0],
            );
            let initials: String = person
                .name
                .split_whitespace()
                .filter_map(|word| word.chars().next())
                .take(2)
                .collect();
            self.text(
                avatar_x + mm(1.2),
                avatar_y + avatar * 0.65,
                6.2,
                &initials.to_uppercase(),
                true,
                true,
            );
            let text_x = avatar_x + avatar + mm(1.2);
            let available = (card_x + card_w - text_x - mm(1.0)).max(1.0);
            let fit = |value: &str, size: f32| {
                let length = value.chars().count().max(1) as f32;
                (available / (length * 0.53)).min(size)
            };
            self.text(
                text_x,
                cursor + mm(if large { 3.7 } else { 3.0 }),
                fit(&person.name, 7.0),
                &person.name,
                true,
                false,
            );
            self.text(
                text_x,
                cursor + mm(if large { 7.4 } else { 6.6 }),
                fit(&person.position, 6.2),
                &person.position,
                false,
                false,
            );
            cursor += card_height + mm(0.8);
        }
        height
    }
}

fn landscape_poster(people: &[Person]) -> Poster {
    let mm = |value: f32| value * POSTER_MM;
    let width = mm(297.0);
    let center = width / 2.0;
    let mut poster = Poster {
        width,
        height: 0.0,
        operations: Vec::new(),
    };
    let collect = |division: &str, role: Option<&str>| -> Vec<&Person> {
        people
            .iter()
            .filter(|p| p.division == division && role.is_none_or(|r| p.role == r))
            .collect()
    };
    let directors = collect("Executive", Some("Director"));
    let deputies = collect("Executive", Some("Vice Director"));
    let ceo = if directors.is_empty() { &deputies } else { &directors };
    let secretary = collect("Secretary", None);
    let divisions = [
        "Secretary",
        "Human Capital",
        "Human Resource",
        "Disciplinary Committee",
        "General Affair",
        "Medical Affair",
        "Forensic",
    ];
    let active = divisions
        .iter()
        .filter(|d| people.iter().any(|p| p.division == **d))
        .count();
    let executive = directors.len() + deputies.len();
    let managers = executive
        + people
            .iter()
            .filter(|p| divisions.contains(&p.division.as_str()))
            .count();
    poster.text(
        center - 82.0,
        mm(6.5),
        15.0,
        &format!("{} HOSPITAL", crate::http::unit_scope::hospital_name().to_uppercase()),
        true,
        false,
    );
    poster.text(center - 128.0, mm(12.5), 18.0, "ORGANIZATIONAL STRUCTURE", true, false);
    let summary = format!("Executive: {executive}   |   Divisi Aktif: {active}   |   Total Manager: {managers}");
    let summary_width = summary.chars().map(|c| if c == ' ' { 0.28 } else { 0.54 }).sum::<f32>() * 7.0;
    poster.text(center - summary_width / 2.0, mm(18.0), 7.0, &summary, false, false);
    let mut y = mm(21.0);
    for (title, group, box_width, large) in [
        ("Chief Executive Officer", ceo.as_slice(), 76.0, true),
        ("Director", directors.as_slice(), 54.0, false),
        ("Deputy Director", deputies.as_slice(), 54.0, false),
        ("Secretary", secretary.as_slice(), 48.0, false),
    ] {
        let h = poster.source_box(center - mm(box_width) / 2.0, y, mm(box_width), title, group, large);
        poster.line(center, y + h, center, y + h + mm(5.0));
        y += h + mm(5.0);
    }
    let column_width = mm(72.0);
    let gap = mm(4.0);
    let start = (width - 3.0 * column_width - 2.0 * gap) / 2.0;
    let branch_y = y - mm(2.0);
    poster.line(center, y - mm(5.0), center, branch_y);
    poster.line(
        start + column_width / 2.0,
        branch_y,
        start + 2.0 * (column_width + gap) + column_width / 2.0,
        branch_y,
    );
    for (index, (title, children)) in [
        ("Human Capital", &["Human Resource", "Disciplinary Committee"][..]),
        ("General Affair", &[][..]),
        ("Medical Affair", &["Forensic"][..]),
    ]
    .iter()
    .enumerate()
    {
        let x = start + index as f32 * (column_width + gap);
        poster.line(x + column_width / 2.0, branch_y, x + column_width / 2.0, y);
        let group = collect(title, None);
        let h = poster.source_box(x, y, column_width, title, &group, false);
        if children.is_empty() {
            continue;
        }
        let child_y = y + h + mm(4.0);
        let child_gap = mm(2.2);
        let child_width = (column_width - child_gap * (children.len() - 1) as f32) / children.len() as f32;
        let middle = y + h + mm(1.8);
        poster.line(x + column_width / 2.0, y + h, x + column_width / 2.0, middle);
        let first = x + child_width / 2.0;
        let last = first + (children.len() - 1) as f32 * (child_width + child_gap);
        poster.line(first, middle, last, middle);
        for (j, child) in children.iter().enumerate() {
            let child_x = x + j as f32 * (child_width + child_gap);
            poster.line(
                child_x + child_width / 2.0,
                middle,
                child_x + child_width / 2.0,
                child_y,
            );
            poster.source_box(child_x, child_y, child_width, child, &collect(child, None), false);
        }
    }
    poster.height = y;
    for (title, children) in [
        ("Human Capital", &["Human Resource", "Disciplinary Committee"][..]),
        ("General Affair", &[][..]),
        ("Medical Affair", &["Forensic"][..]),
    ] {
        let main = Poster::source_box_height(&collect(title, None), false);
        let child = children
            .iter()
            .map(|c| Poster::source_box_height(&collect(c, None), false))
            .fold(0.0_f32, f32::max);
        poster.height = poster
            .height
            .max(y + main + if child > 0.0 { mm(4.0) + child } else { 0.0 });
    }
    poster.height += mm(2.0);
    poster
}
