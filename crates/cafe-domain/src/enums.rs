use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UserRole {
    Owner,
    BranchManager,
    Employee,
    Cashier,
    Waiter,
}

impl UserRole {
    pub const ALL: [Self; 5] = [
        Self::Owner,
        Self::BranchManager,
        Self::Employee,
        Self::Cashier,
        Self::Waiter,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Owner => "owner",
            Self::BranchManager => "branch_manager",
            Self::Employee => "employee",
            Self::Cashier => "cashier",
            Self::Waiter => "waiter",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OrderStatus {
    Pending,
    Preparing,
    Ready,
    OutForDelivery,
    Delivered,
    Completed,
    Cancelled,
}

impl OrderStatus {
    pub const ALL: [Self; 7] = [
        Self::Pending,
        Self::Preparing,
        Self::Ready,
        Self::OutForDelivery,
        Self::Delivered,
        Self::Completed,
        Self::Cancelled,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Preparing => "preparing",
            Self::Ready => "ready",
            Self::OutForDelivery => "out_for_delivery",
            Self::Delivered => "delivered",
            Self::Completed => "completed",
            Self::Cancelled => "cancelled",
        }
    }

    /// Enforces the authoritative order lifecycle transitions.
    pub const fn can_transition_to(self, next: Self) -> bool {
        matches!(
            (self, next),
            (
                Self::Pending,
                Self::Preparing
                    | Self::Ready
                    | Self::OutForDelivery
                    | Self::Delivered
                    | Self::Cancelled
            ) | (
                Self::Preparing,
                Self::Ready | Self::OutForDelivery | Self::Delivered | Self::Cancelled
            ) | (
                Self::Ready,
                Self::OutForDelivery | Self::Completed | Self::Delivered | Self::Cancelled
            ) | (
                Self::OutForDelivery,
                Self::Delivered | Self::Completed | Self::Cancelled
            ) | (Self::Delivered, Self::Completed | Self::Cancelled)
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OrderType {
    DineIn,
    Delivery,
    Takeaway,
}

impl OrderType {
    pub const ALL: [Self; 3] = [Self::DineIn, Self::Delivery, Self::Takeaway];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::DineIn => "dine_in",
            Self::Delivery => "delivery",
            Self::Takeaway => "takeaway",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InvoiceStatus {
    Completed,
    Cancelled,
}

impl InvoiceStatus {
    pub const ALL: [Self; 2] = [Self::Completed, Self::Cancelled];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Completed => "completed",
            Self::Cancelled => "cancelled",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PaymentMethod {
    Cash,
    CreditCard,
    BankTransfer,
    Other,
}

impl PaymentMethod {
    pub const ALL: [Self; 4] = [
        Self::Cash,
        Self::CreditCard,
        Self::BankTransfer,
        Self::Other,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Cash => "cash",
            Self::CreditCard => "credit_card",
            Self::BankTransfer => "bank_transfer",
            Self::Other => "other",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ServiceChargeType {
    Fixed,
    Percentage,
}

impl ServiceChargeType {
    pub const ALL: [Self; 2] = [Self::Fixed, Self::Percentage];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Fixed => "fixed",
            Self::Percentage => "percentage",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TableStatus {
    Available,
    Occupied,
    Reserved,
}

impl TableStatus {
    pub const ALL: [Self; 3] = [Self::Available, Self::Occupied, Self::Reserved];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Available => "available",
            Self::Occupied => "occupied",
            Self::Reserved => "reserved",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TableRequestStatus {
    Pending,
    Approved,
    Rejected,
}

impl TableRequestStatus {
    pub const ALL: [Self; 3] = [Self::Pending, Self::Approved, Self::Rejected];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Approved => "approved",
            Self::Rejected => "rejected",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReservationStatus {
    Pending,
    Confirmed,
    Completed,
    Cancelled,
}

impl ReservationStatus {
    pub const ALL: [Self; 4] = [
        Self::Pending,
        Self::Confirmed,
        Self::Completed,
        Self::Cancelled,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Confirmed => "confirmed",
            Self::Completed => "completed",
            Self::Cancelled => "cancelled",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InventoryChangeType {
    Add,
    Remove,
    Order,
    Waste,
    Audit,
    TransferIn,
    TransferOut,
}

impl InventoryChangeType {
    pub const ALL: [Self; 7] = [
        Self::Add,
        Self::Remove,
        Self::Order,
        Self::Waste,
        Self::Audit,
        Self::TransferIn,
        Self::TransferOut,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Add => "add",
            Self::Remove => "remove",
            Self::Order => "order",
            Self::Waste => "waste",
            Self::Audit => "audit",
            Self::TransferIn => "transfer_in",
            Self::TransferOut => "transfer_out",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_ten_enums_expose_expected_strings() {
        assert_eq!(UserRole::ALL.len(), 5);
        assert_eq!(UserRole::BranchManager.as_str(), "branch_manager");
        assert_eq!(OrderStatus::ALL.len(), 7);
        assert_eq!(OrderStatus::OutForDelivery.as_str(), "out_for_delivery");
        assert_eq!(OrderType::ALL.len(), 3);
        assert_eq!(OrderType::DineIn.as_str(), "dine_in");
        assert_eq!(InvoiceStatus::ALL.len(), 2);
        assert_eq!(PaymentMethod::ALL.len(), 4);
        assert_eq!(PaymentMethod::CreditCard.as_str(), "credit_card");
        assert_eq!(ServiceChargeType::ALL.len(), 2);
        assert_eq!(TableStatus::ALL.len(), 3);
        assert_eq!(TableRequestStatus::ALL.len(), 3);
        assert_eq!(ReservationStatus::ALL.len(), 4);
        assert_eq!(InventoryChangeType::ALL.len(), 7);
    }

    #[test]
    fn order_state_machine_enforces_valid_transitions() {
        assert!(OrderStatus::Pending.can_transition_to(OrderStatus::Preparing));
        assert!(OrderStatus::Pending.can_transition_to(OrderStatus::Delivered));
        assert!(OrderStatus::Pending.can_transition_to(OrderStatus::Cancelled));
        assert!(!OrderStatus::Pending.can_transition_to(OrderStatus::Completed));

        assert!(OrderStatus::Preparing.can_transition_to(OrderStatus::Ready));
        assert!(OrderStatus::Preparing.can_transition_to(OrderStatus::Delivered));
        assert!(OrderStatus::Ready.can_transition_to(OrderStatus::Completed));
        assert!(OrderStatus::Ready.can_transition_to(OrderStatus::Delivered));
        assert!(OrderStatus::Delivered.can_transition_to(OrderStatus::Completed));
        assert!(OrderStatus::Delivered.can_transition_to(OrderStatus::Cancelled));

        assert!(!OrderStatus::Completed.can_transition_to(OrderStatus::Cancelled));
        assert!(!OrderStatus::Cancelled.can_transition_to(OrderStatus::Pending));
    }
}
