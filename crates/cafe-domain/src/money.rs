use crate::ServiceChargeType;
use rust_decimal::prelude::*;
use rust_decimal_macros::dec;
use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum MoneyError {
    #[error("subtotal cannot be negative")]
    NegativeSubtotal,
    #[error("discount cannot be negative or exceed subtotal")]
    InvalidDiscount,
    #[error("tax rate cannot be negative")]
    NegativeTaxRate,
    #[error("service charge value cannot be negative")]
    NegativeServiceCharge,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InvoiceCalculation {
    pub subtotal: Decimal,
    pub discount: Decimal,
    pub taxable_amount: Decimal,
    pub tax_amount: Decimal,
    pub service_charge_amount: Decimal,
    pub final_amount: Decimal,
}

fn round2(val: Decimal) -> Decimal {
    val.round_dp_with_strategy(2, RoundingStrategy::MidpointAwayFromZero)
}

/// Authoritative server-side invoice math using exact base-10 decimals.
pub fn calculate_invoice_totals(
    subtotal: Decimal,
    discount: Decimal,
    tax_rate_pct: Decimal,
    service_charge_type: ServiceChargeType,
    service_charge_value: Decimal,
) -> Result<InvoiceCalculation, MoneyError> {
    if subtotal < Decimal::ZERO {
        return Err(MoneyError::NegativeSubtotal);
    }
    if discount < Decimal::ZERO || discount > subtotal {
        return Err(MoneyError::InvalidDiscount);
    }
    if tax_rate_pct < Decimal::ZERO {
        return Err(MoneyError::NegativeTaxRate);
    }
    if service_charge_value < Decimal::ZERO {
        return Err(MoneyError::NegativeServiceCharge);
    }

    let subtotal = round2(subtotal);
    let discount = round2(discount);
    let taxable_amount = round2(subtotal - discount);
    let tax_amount = round2(taxable_amount * tax_rate_pct / dec!(100));

    let service_charge_amount = match service_charge_type {
        ServiceChargeType::Fixed => round2(service_charge_value),
        ServiceChargeType::Percentage => round2(taxable_amount * service_charge_value / dec!(100)),
    };

    let final_amount = round2(taxable_amount + tax_amount + service_charge_amount);

    Ok(InvoiceCalculation {
        subtotal,
        discount,
        taxable_amount,
        tax_amount,
        service_charge_amount,
        final_amount,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calculates_percentage_tax_and_service_accurately() {
        let calc = calculate_invoice_totals(
            dec!(200.00),
            dec!(20.00),
            dec!(14.00),
            ServiceChargeType::Percentage,
            dec!(5.00),
        )
        .expect("valid calculation");

        assert_eq!(calc.subtotal, dec!(200.00));
        assert_eq!(calc.discount, dec!(20.00));
        assert_eq!(calc.taxable_amount, dec!(180.00));
        assert_eq!(calc.tax_amount, dec!(25.20));
        assert_eq!(calc.service_charge_amount, dec!(9.00));
        assert_eq!(calc.final_amount, dec!(214.20));
    }

    #[test]
    fn calculates_fixed_service_charge_without_discount_double_deduction() {
        let calc = calculate_invoice_totals(
            dec!(100.00),
            dec!(10.00),
            dec!(14.00),
            ServiceChargeType::Fixed,
            dec!(15.00),
        )
        .expect("valid calculation");

        assert_eq!(calc.taxable_amount, dec!(90.00));
        assert_eq!(calc.tax_amount, dec!(12.60));
        assert_eq!(calc.service_charge_amount, dec!(15.00));
        assert_eq!(calc.final_amount, dec!(117.60));
    }

    #[test]
    fn rejects_excessive_discount_or_negative_inputs() {
        assert_eq!(
            calculate_invoice_totals(
                dec!(50),
                dec!(60),
                dec!(14),
                ServiceChargeType::Fixed,
                dec!(0)
            ),
            Err(MoneyError::InvalidDiscount)
        );
        assert_eq!(
            calculate_invoice_totals(
                dec!(-10),
                dec!(0),
                dec!(14),
                ServiceChargeType::Fixed,
                dec!(0)
            ),
            Err(MoneyError::NegativeSubtotal)
        );
    }
}
