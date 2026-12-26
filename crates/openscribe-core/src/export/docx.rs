use std::io::{Cursor, Write};

use zip::CompressionMethod;
use zip::write::{SimpleFileOptions, ZipWriter};

use super::{Block, Doc, Result, callout, fit_png, markup, text_lines};
use crate::describe::plain;
use crate::model::StepKind;

const PAGE_W_TWIPS: u32 = 11906;
const PAGE_H_TWIPS: u32 = 16838;
const MARGIN_TWIPS: u32 = 1134;
const CONTENT_TWIPS: u32 = PAGE_W_TWIPS - 2 * MARGIN_TWIPS;
const STEP_INDENT_TWIPS: u32 = 454;
const EMU_PER_TWIP: u64 = 635;
const EMU_PER_PX: u64 = 9525;
const MAX_IMAGE_H: u64 = 8 * 914_400;

const W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

fn esc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            // Control characters aren't allowed in XML 1.0, even escaped.
            '\t' | '\n' | '\r' => out.push(c),
            c if c < ' ' || c == '\u{FFFE}' || c == '\u{FFFF}' => {}
            c => out.push(c),
        }
    }
    out
}

fn run(text: &str, bold: bool, rpr: &str) -> String {
    let mut out = String::new();
    for (i, line) in text.split('\n').enumerate() {
        out.push_str("<w:r>");
        if bold || !rpr.is_empty() {
            out.push_str("<w:rPr>");
            if bold {
                out.push_str("<w:b/><w:bCs/>");
            }
            out.push_str(rpr);
            out.push_str("</w:rPr>");
        }
        if i > 0 {
            out.push_str("<w:br/>");
        }
        out.push_str(&format!(
            "<w:t xml:space=\"preserve\">{}</w:t></w:r>",
            esc(line)
        ));
    }
    out
}

fn marked(text: &str, color: Option<&str>) -> String {
    let m = markup(text);
    let em = m.emphasis;
    let mut rpr = String::new();
    if em {
        rpr.push_str("<w:i/><w:iCs/>");
    }
    match (color, em) {
        (Some(c), _) => rpr.push_str(&format!("<w:color w:val=\"{c}\"/>")),
        (None, true) => rpr.push_str("<w:color w:val=\"71717A\"/>"),
        (None, false) => {}
    }
    m.runs.iter().map(|r| run(r.text, r.bold, &rpr)).collect()
}

fn para(ppr: &str, content: &str) -> String {
    if ppr.is_empty() {
        format!("<w:p>{content}</w:p>")
    } else {
        format!("<w:p><w:pPr>{ppr}</w:pPr>{content}</w:p>")
    }
}

fn styled(style: &str, extra: &str, content: &str) -> String {
    para(&format!("<w:pStyle w:val=\"{style}\"/>{extra}"), content)
}

fn table(
    widths: &[u32],
    head: Option<&[&str]>,
    rows: &[Vec<String>],
    grey_first_col: bool,
) -> String {
    let mut t = String::from(
        "<w:tbl><w:tblPr><w:tblStyle w:val=\"OpenScribeTable\"/><w:tblW w:w=\"0\" w:type=\"auto\"/><w:tblLayout w:type=\"fixed\"/><w:tblLook w:val=\"0000\" w:firstRow=\"0\" w:lastRow=\"0\" w:firstColumn=\"0\" w:lastColumn=\"0\" w:noHBand=\"1\" w:noVBand=\"1\"/></w:tblPr><w:tblGrid>",
    );
    for w in widths {
        t.push_str(&format!("<w:gridCol w:w=\"{w}\"/>"));
    }
    t.push_str("</w:tblGrid>");
    let mut row = |cells: &[&str], header: bool| {
        t.push_str("<w:tr>");
        if header {
            t.push_str("<w:trPr><w:cantSplit/><w:tblHeader/></w:trPr>");
        } else {
            t.push_str("<w:trPr><w:cantSplit/></w:trPr>");
        }
        for (i, (w, text)) in widths.iter().zip(cells).enumerate() {
            let shade = if header {
                "<w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"F4F4F5\"/>"
            } else {
                ""
            };
            let rpr = if grey_first_col && i == 0 && !header {
                "<w:color w:val=\"71717A\"/>"
            } else {
                ""
            };
            t.push_str(&format!(
                "<w:tc><w:tcPr><w:tcW w:w=\"{w}\" w:type=\"dxa\"/>{shade}</w:tcPr>{}</w:tc>",
                styled("TableText", "", &run(text, header, rpr))
            ));
        }
        t.push_str("</w:tr>");
    };
    if let Some(head) = head {
        row(head, true);
    }
    for r in rows {
        let cells: Vec<&str> = r.iter().map(String::as_str).collect();
        row(&cells, false);
    }
    t.push_str("</w:tbl>");
    // Word merges tables that touch and wants a paragraph between them.
    t.push_str(&styled("Spacer", "", ""));
    t
}

struct Picture {
    rel: String,
    png: Vec<u8>,
}

fn picture(n: usize, png: &[u8], alt: &str) -> Result<(String, Picture)> {
    let (png, w, h) = fit_png(png)?;
    let max_w = u64::from(CONTENT_TWIPS - STEP_INDENT_TWIPS) * EMU_PER_TWIP;
    let mut cx = max_w.min(u64::from(w) * EMU_PER_PX);
    let mut cy = cx * u64::from(h) / u64::from(w.max(1));
    if cy > MAX_IMAGE_H {
        cx = cx * MAX_IMAGE_H / cy;
        cy = MAX_IMAGE_H;
    }
    let rel = format!("rIdImg{n}");
    let alt = esc(alt);
    let xml = format!(
        "<w:r><w:drawing><wp:inline distT=\"0\" distB=\"0\" distL=\"0\" distR=\"0\"><wp:extent cx=\"{cx}\" cy=\"{cy}\"/><wp:effectExtent l=\"0\" t=\"0\" r=\"0\" b=\"0\"/><wp:docPr id=\"{n}\" name=\"Screenshot {n}\" descr=\"{alt}\"/><wp:cNvGraphicFramePr><a:graphicFrameLocks noChangeAspect=\"1\"/></wp:cNvGraphicFramePr><a:graphic><a:graphicData uri=\"http://schemas.openxmlformats.org/drawingml/2006/picture\"><pic:pic><pic:nvPicPr><pic:cNvPr id=\"{n}\" name=\"step-{n:03}.png\" descr=\"{alt}\"/><pic:cNvPicPr><a:picLocks noChangeAspect=\"1\"/></pic:cNvPicPr></pic:nvPicPr><pic:blipFill><a:blip r:embed=\"{rel}\"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill><pic:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"{cx}\" cy=\"{cy}\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom><a:ln w=\"9525\"><a:solidFill><a:srgbClr val=\"E4E4E7\"/></a:solidFill></a:ln></pic:spPr></pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing></w:r>"
    );
    Ok((xml, Picture { rel, png }))
}

fn body(doc: &Doc, pictures: &mut Vec<Picture>) -> Result<String> {
    let mut b = styled("Title", "", &run(&doc.title, false, ""));
    b.push_str(&styled("Subtitle", "", &run(&doc.subtitle, false, "")));
    for block in &doc.blocks {
        match block {
            Block::Meta(rows) => {
                let rows: Vec<Vec<String>> = rows
                    .iter()
                    .map(|(k, v)| vec![k.to_string(), v.clone()])
                    .collect();
                b.push_str(&table(&[2268, CONTENT_TWIPS - 2268], None, &rows, true));
            }
            Block::Heading(h) => b.push_str(&styled("Heading1", "", &run(h, false, ""))),
            Block::Text(t) => {
                for line in text_lines(t) {
                    let style = if line.bullet { "ListBullet" } else { "Normal" };
                    b.push_str(&styled(style, "", &marked(line.text, None)));
                }
            }
            Block::Step {
                kind: StepKind::Heading,
                text,
                ..
            } => b.push_str(&styled("Heading2", "", &marked(text, None))),
            Block::Step {
                number,
                kind,
                text,
                image,
            } => {
                if let Some((_, label)) = callout(*kind) {
                    let (style, color) = if *kind == StepKind::Tip {
                        ("Tip", "047857")
                    } else {
                        ("Alert", "C2410C")
                    };
                    let rpr = format!("<w:color w:val=\"{color}\"/>");
                    let content =
                        run(&format!("{label}: "), true, &rpr) + &marked(text, Some(color));
                    b.push_str(&styled(style, "", &content));
                    continue;
                }
                let mut content = String::new();
                if let Some(n) = number {
                    content.push_str(&run(&format!("{n}."), true, "<w:color w:val=\"4F46E5\"/>"));
                }
                content.push_str("<w:r><w:tab/></w:r>");
                content.push_str(&marked(text, None));
                let keep = if image.is_some() { "<w:keepNext/>" } else { "" };
                b.push_str(&styled("Step", keep, &content));
                if let Some(png) = image {
                    let (xml, pic) = picture(pictures.len() + 1, png, &plain(text))?;
                    pictures.push(pic);
                    b.push_str(&styled("Screenshot", "", &xml));
                }
            }
            Block::Revisions(rows) => {
                let rows: Vec<Vec<String>> = rows
                    .iter()
                    .map(|(v, d, n)| vec![v.clone(), d.clone(), n.clone()])
                    .collect();
                b.push_str(&table(
                    &[1418, 1985, CONTENT_TWIPS - 1418 - 1985],
                    Some(&["Version", "Date", "Change"]),
                    &rows,
                    false,
                ));
            }
        }
    }
    Ok(b)
}

fn document(body: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<w:document xmlns:w=\"{W}\" xmlns:r=\"{R}\" xmlns:wp=\"http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing\" xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:pic=\"http://schemas.openxmlformats.org/drawingml/2006/picture\"><w:body>{body}<w:sectPr><w:footerReference w:type=\"default\" r:id=\"rIdFooter\"/><w:pgSz w:w=\"{PAGE_W_TWIPS}\" w:h=\"{PAGE_H_TWIPS}\"/><w:pgMar w:top=\"{MARGIN_TWIPS}\" w:right=\"{MARGIN_TWIPS}\" w:bottom=\"{MARGIN_TWIPS}\" w:left=\"{MARGIN_TWIPS}\" w:header=\"567\" w:footer=\"567\" w:gutter=\"0\"/></w:sectPr></w:body></w:document>"
    )
}

fn footer() -> String {
    let field = |instr: &str| {
        format!("<w:fldSimple w:instr=\" {instr} \"><w:r><w:t>1</w:t></w:r></w:fldSimple>")
    };
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<w:ftr xmlns:w=\"{W}\" xmlns:r=\"{R}\">{}</w:ftr>",
        styled(
            "Footer",
            "",
            &format!(
                "{}<w:r><w:tab/></w:r>{}{}{}{}",
                run("Made with OpenScribe", false, ""),
                run("Page ", false, ""),
                field("PAGE"),
                run(" of ", false, ""),
                field("NUMPAGES"),
            )
        )
    )
}

fn styles() -> String {
    let para = |id: &str, name: &str, extra: &str, ppr: &str, rpr: &str| {
        format!(
            "<w:style w:type=\"paragraph\" w:styleId=\"{id}\"><w:name w:val=\"{name}\"/><w:basedOn w:val=\"Normal\"/>{extra}<w:qFormat/><w:pPr>{ppr}</w:pPr><w:rPr>{rpr}</w:rPr></w:style>"
        )
    };
    let callout = |id: &str, fill: &str, line: &str| {
        para(
            id,
            id,
            "",
            &format!(
                "<w:keepLines/><w:pBdr><w:left w:val=\"single\" w:sz=\"18\" w:space=\"6\" w:color=\"{line}\"/></w:pBdr><w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"{fill}\"/><w:spacing w:before=\"120\" w:after=\"240\"/><w:ind w:left=\"170\" w:right=\"113\"/>"
            ),
            &format!("<w:color w:val=\"{line}\"/>"),
        )
    };
    let mut s = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<w:styles xmlns:w=\"{W}\"><w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii=\"Calibri\" w:hAnsi=\"Calibri\" w:eastAsia=\"Calibri\" w:cs=\"Calibri\"/><w:color w:val=\"18181B\"/><w:sz w:val=\"22\"/><w:szCs w:val=\"22\"/><w:lang w:val=\"en-US\"/></w:rPr></w:rPrDefault><w:pPrDefault><w:pPr><w:spacing w:after=\"120\" w:line=\"276\" w:lineRule=\"auto\"/></w:pPr></w:pPrDefault></w:docDefaults><w:style w:type=\"paragraph\" w:default=\"1\" w:styleId=\"Normal\"><w:name w:val=\"Normal\"/><w:qFormat/></w:style>"
    );
    s.push_str(&para(
        "Title",
        "Title",
        "<w:next w:val=\"Subtitle\"/>",
        "<w:spacing w:after=\"60\" w:line=\"240\" w:lineRule=\"auto\"/>",
        "<w:b/><w:bCs/><w:sz w:val=\"48\"/><w:szCs w:val=\"48\"/>",
    ));
    s.push_str(&para(
        "Subtitle",
        "Subtitle",
        "<w:next w:val=\"Normal\"/>",
        "<w:spacing w:after=\"360\"/>",
        "<w:color w:val=\"71717A\"/>",
    ));
    s.push_str(&para(
        "Heading1",
        "heading 1",
        "<w:next w:val=\"Normal\"/>",
        "<w:keepNext/><w:keepLines/><w:pBdr><w:top w:val=\"single\" w:sz=\"4\" w:space=\"8\" w:color=\"E4E4E7\"/></w:pBdr><w:spacing w:before=\"360\" w:after=\"160\"/><w:outlineLvl w:val=\"0\"/>",
        "<w:b/><w:bCs/><w:sz w:val=\"30\"/><w:szCs w:val=\"30\"/>",
    ));
    s.push_str(&para(
        "Heading2",
        "heading 2",
        "<w:next w:val=\"Normal\"/>",
        "<w:keepNext/><w:keepLines/><w:spacing w:before=\"240\" w:after=\"100\"/><w:outlineLvl w:val=\"1\"/>",
        "<w:b/><w:bCs/><w:sz w:val=\"24\"/><w:szCs w:val=\"24\"/>",
    ));
    s.push_str(&para(
        "ListBullet",
        "List Bullet",
        "",
        "<w:numPr><w:ilvl w:val=\"0\"/><w:numId w:val=\"1\"/></w:numPr><w:spacing w:after=\"60\"/>",
        "",
    ));
    s.push_str(&para(
        "Step",
        "Step",
        "<w:next w:val=\"Screenshot\"/>",
        &format!("<w:keepLines/><w:tabs><w:tab w:val=\"left\" w:pos=\"{STEP_INDENT_TWIPS}\"/></w:tabs><w:spacing w:before=\"120\" w:after=\"100\"/><w:ind w:left=\"{STEP_INDENT_TWIPS}\" w:hanging=\"{STEP_INDENT_TWIPS}\"/>"),
        "",
    ));
    s.push_str(&para(
        "Screenshot",
        "Screenshot",
        "<w:next w:val=\"Step\"/>",
        &format!("<w:spacing w:after=\"240\"/><w:ind w:left=\"{STEP_INDENT_TWIPS}\"/>"),
        "",
    ));
    s.push_str(&callout("Tip", "ECFDF5", "047857"));
    s.push_str(&callout("Alert", "FFF7ED", "C2410C"));
    s.push_str(&para(
        "TableText",
        "Table Text",
        "",
        "<w:spacing w:after=\"0\" w:line=\"240\" w:lineRule=\"auto\"/>",
        "<w:sz w:val=\"19\"/><w:szCs w:val=\"19\"/>",
    ));
    s.push_str(&para(
        "Spacer",
        "Spacer",
        "",
        "<w:spacing w:after=\"120\" w:line=\"120\" w:lineRule=\"exact\"/>",
        "<w:sz w:val=\"8\"/><w:szCs w:val=\"8\"/>",
    ));
    s.push_str(&para(
        "Footer",
        "footer",
        "",
        &format!("<w:tabs><w:tab w:val=\"right\" w:pos=\"{CONTENT_TWIPS}\"/></w:tabs><w:spacing w:after=\"0\"/>"),
        "<w:color w:val=\"71717A\"/><w:sz w:val=\"17\"/><w:szCs w:val=\"17\"/>",
    ));
    let border = |side: &str| {
        format!("<w:{side} w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"E4E4E7\"/>")
    };
    let borders: String = ["top", "left", "bottom", "right", "insideH", "insideV"]
        .iter()
        .map(|s| border(s))
        .collect();
    s.push_str(&format!(
        "<w:style w:type=\"table\" w:styleId=\"OpenScribeTable\"><w:name w:val=\"OpenScribe Table\"/><w:tblPr><w:tblBorders>{borders}</w:tblBorders><w:tblCellMar><w:top w:w=\"80\" w:type=\"dxa\"/><w:left w:w=\"120\" w:type=\"dxa\"/><w:bottom w:w=\"80\" w:type=\"dxa\"/><w:right w:w=\"120\" w:type=\"dxa\"/></w:tblCellMar></w:tblPr></w:style>"
    ));
    s.push_str("</w:styles>");
    s
}

fn numbering() -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<w:numbering xmlns:w=\"{W}\"><w:abstractNum w:abstractNumId=\"0\"><w:multiLevelType w:val=\"singleLevel\"/><w:lvl w:ilvl=\"0\"><w:start w:val=\"1\"/><w:numFmt w:val=\"bullet\"/><w:lvlText w:val=\"\u{2022}\"/><w:lvlJc w:val=\"left\"/><w:pPr><w:ind w:left=\"360\" w:hanging=\"240\"/></w:pPr></w:lvl></w:abstractNum><w:num w:numId=\"1\"><w:abstractNumId w:val=\"0\"/></w:num></w:numbering>"
    )
}

const CONTENT_TYPES: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/><Default Extension=\"png\" ContentType=\"image/png\"/><Override PartName=\"/word/document.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml\"/><Override PartName=\"/word/styles.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml\"/><Override PartName=\"/word/numbering.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.numbering+xml\"/><Override PartName=\"/word/footer1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.footer+xml\"/><Override PartName=\"/docProps/core.xml\" ContentType=\"application/vnd.openxmlformats-package.core-properties+xml\"/><Override PartName=\"/docProps/app.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.extended-properties+xml\"/></Types>";

const ROOT_RELS: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"word/document.xml\"/><Relationship Id=\"rId2\" Type=\"http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties\" Target=\"docProps/core.xml\"/><Relationship Id=\"rId3\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/extended-properties\" Target=\"docProps/app.xml\"/></Relationships>";

const APP: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Properties xmlns=\"http://schemas.openxmlformats.org/officeDocument/2006/extended-properties\"><Application>OpenScribe</Application></Properties>";

fn document_rels(pictures: &[Picture]) -> String {
    let rel = |id: &str, kind: &str, target: &str| {
        format!("<Relationship Id=\"{id}\" Type=\"{R}/{kind}\" Target=\"{target}\"/>")
    };
    let mut s = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">",
    );
    s.push_str(&rel("rIdStyles", "styles", "styles.xml"));
    s.push_str(&rel("rIdNumbering", "numbering", "numbering.xml"));
    s.push_str(&rel("rIdFooter", "footer", "footer1.xml"));
    for (i, p) in pictures.iter().enumerate() {
        s.push_str(&rel(
            &p.rel,
            "image",
            &format!("media/step-{:03}.png", i + 1),
        ));
    }
    s.push_str("</Relationships>");
    s
}

fn core(title: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<cp:coreProperties xmlns:cp=\"http://schemas.openxmlformats.org/package/2006/metadata/core-properties\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\" xmlns:dcterms=\"http://purl.org/dc/terms/\" xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\"><dc:title>{}</dc:title></cp:coreProperties>",
        esc(title)
    )
}

pub(super) fn render(doc: &Doc) -> Result<Vec<u8>> {
    let mut pictures = Vec::new();
    let body = body(doc, &mut pictures)?;
    let err = |e: zip::result::ZipError| e.to_string();
    let deflate = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let parts = [
        ("[Content_Types].xml", CONTENT_TYPES.to_string()),
        ("_rels/.rels", ROOT_RELS.to_string()),
        ("docProps/core.xml", core(&doc.title)),
        ("docProps/app.xml", APP.to_string()),
        ("word/document.xml", document(&body)),
        ("word/styles.xml", styles()),
        ("word/numbering.xml", numbering()),
        ("word/footer1.xml", footer()),
        ("word/_rels/document.xml.rels", document_rels(&pictures)),
    ];
    for (name, xml) in parts {
        zip.start_file(name, deflate).map_err(err)?;
        zip.write_all(xml.as_bytes()).map_err(|e| e.to_string())?;
    }
    for (i, p) in pictures.iter().enumerate() {
        zip.start_file(format!("word/media/step-{:03}.png", i + 1), stored)
            .map_err(err)?;
        zip.write_all(&p.png).map_err(|e| e.to_string())?;
    }
    Ok(zip.finish().map_err(err)?.into_inner())
}
