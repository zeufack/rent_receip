use rent_receip::money::Cents;
use rent_receip::receipt::Receipt;
use rent_receip::render::{Renderer, TypstRenderer};

fn sample_receipt() -> Receipt {
    Receipt {
        number: "Q-0001".to_string(),
        date: "08/11/2026".to_string(),
        period: "Novembre 2026".to_string(),
        period_start: "05/11/2026".to_string(),
        period_end: "04/12/2026".to_string(),
        lessor_name: "Jean Dupont".to_string(),
        lessor_address: "12 rue des Lilas, 69003 Lyon".to_string(),
        lessee_name: "Marie Dubois".to_string(),
        lessee_address: "8 place Bellecour, 69002 Lyon".to_string(),
        lessee_civility: "Madame".to_string(),
        property_address: "Appartement 3, 12 rue des Lilas, 69003 Lyon".to_string(),
        city: "Lyon".to_string(),
        rent: Cents(62_000),
        charges: Cents(4_530),
        energy: Cents::ZERO,
        total: Cents(66_530),
        currency: "EUR".to_string(),
        payment_method: "Virement".to_string(),
        payment_date: "05/11/2026".to_string(),
    }
}

#[test]
fn renders_a_valid_pdf() {
    let pdf = TypstRenderer::new()
        .render(&sample_receipt())
        .expect("the receipt should render");

    assert!(pdf.starts_with(b"%PDF-"), "output should be a PDF");
    assert!(pdf.len() > 1_000, "output should not be empty");
}
