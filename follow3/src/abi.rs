//! Polymarket CLOB 合约 ABI 定义
//!
//! 包含 V1 和 V2 两个版本的 `matchOrders` 函数签名及其关联的 `ClobOrder` 结构体。

/// V1 版本 CLOB 合约 ABI（含 taker 字段、feeRateBps、expiration、nonce）。
pub mod v1 {
    use alloy_sol_types::sol;

    sol! {
        struct ClobOrder {
            uint256 salt;
            address maker;
            address signer;
            address taker;
            uint256 tokenId;
            uint256 makerAmount;
            uint256 takerAmount;
            uint256 expiration;
            uint256 nonce;
            uint256 feeRateBps;
            uint8 side;
            uint8 signatureType;
            bytes signature;
        }

        function matchOrders(
            ClobOrder takerOrder,
            ClobOrder[] makerOrders,
            uint256 takerFillAmount,
            uint256 takerReceiveAmount,
            uint256[] makerFillAmounts,
            uint256 takerFeeAmount,
            uint256[] makerFeeAmounts
        );
    }
}

/// V2 版本 CLOB 合约 ABI（无 taker 字段，新增 timestamp/metadata/builder）。
pub mod v2 {
    use alloy_sol_types::sol;

    sol! {
        struct ClobOrder {
            uint256 salt;
            address maker;
            address signer;
            uint256 tokenId;
            uint256 makerAmount;
            uint256 takerAmount;
            uint8 side;
            uint8 signatureType;
            uint256 timestamp;
            bytes32 metadata;
            bytes32 builder;
            bytes signature;
        }

        function matchOrders(
            bytes32 conditionId,
            ClobOrder takerOrder,
            ClobOrder[] makerOrders,
            uint256 takerFillAmount,
            uint256[] makerFillAmounts,
            uint256 takerFeeAmount,
            uint256[] makerFeeAmounts
        );
    }
}
