// After cargo run --example searchable, verify system text selection.
import Foundation
import PDFKit

for item in ["review", "single", "album", "pages", "plain"] {
    let path = URL(fileURLWithPath: "target/pdf-check/\(item).pdf")
    guard let doc = PDFDocument(url: path) else { fatalError(item) }
    let text = doc.string ?? ""
    print(item, doc.pageCount, text.debugDescription)
    for term in ["图片处理", "12345"] {
        let results = doc.findString(term, withOptions: [])
        if item == "plain" {
            precondition(results.isEmpty)
        } else {
            precondition(results.count == 1 && results[0].string == term)
            let selection = results[0]
            let page = selection.pages[0]
            let bounds = selection.bounds(for: page)
            precondition(!bounds.isEmpty && page.bounds(for: .mediaBox).contains(bounds))
            print(term, bounds)
        }
    }
}
let file = URL(fileURLWithPath: "target/pdf-check/long.pdf")
let actual = PDFDocument(url: file)?.string?.filter { !$0.isWhitespace } ?? ""
let expected = (0..<448).map { String(UnicodeScalar(0x4e00+$0)!) }.joined()
precondition(actual == expected)
print("long", actual.count)
