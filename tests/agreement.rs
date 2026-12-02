use office2pdf::config::ConvertOptions;
use office2pdf::internal::{DocxParser, Parser};
use office2pdf::ir::{Block, Page};

#[test]
fn agreement_keeps_skipped_columns_and_declared_indents() {
    let bytes = include_bytes!("../examples/mau-bien-ban-thoa-thuan.docx");
    let (doc, _) = DocxParser.parse(bytes, &ConvertOptions::default()).unwrap();
    let Page::Flow(page) = &doc.pages[0] else {
        panic!("Expected the DOCX body")
    };
    let tables: Vec<_> = page
        .content
        .iter()
        .filter_map(|block| {
            if let Block::Table(table) = block {
                Some(table)
            } else {
                None
            }
        })
        .collect();

    assert_eq!(tables.len(), 4);
    let applicant = tables[0];
    assert_eq!(applicant.word_indent, Some(-1.7));
    assert_eq!(applicant.column_widths.len(), 7);
    for row in &applicant.rows[..2] {
        assert_eq!(row.cells.len(), 7);
        assert!(row.cells[0].content.is_empty());
        assert!(!row.cells[1].content.is_empty());
    }
    assert_eq!(applicant.rows[2].cells.last().unwrap().col_span, 4);
    assert_eq!(tables[1].word_indent, None);
    assert_eq!(tables[2].word_indent, Some(0.0));
    assert_eq!(tables[3].word_indent, Some(0.0));
}
