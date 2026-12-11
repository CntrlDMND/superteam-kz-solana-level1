# Superteam KZ Level 1 — задание `task/03-escrow`

Решение задания 3 курса Superteam KZ: Anchor-программа `programs/escrow`, минимальное DeFi-приложение,
которое блокирует Token-2022 токены отправителя до завершения (`release`) или отмены (`cancel`) сделки.
Ветка `task/03-escrow` продолжает `task/02-burn`, поэтому токен-программа из заданий 1 и 2 и её тесты тоже на месте.
Исходный starter: [SuperteamKZ/education](https://github.com/SuperteamKZ/education) (`main` @ `25fadb0`).

## Версии

| Компонент | Версия |
|---|---|
| Anchor CLI и crates (`anchor-lang`, `anchor-spl`) | `1.1.2` |
| Solana CLI / `cargo-build-sbf` (Agave) | `3.1.10` (platform-tools `v1.52`) |
| Rust (`rust-toolchain.toml`) | `1.89.0` |
| LiteSVM | `0.10.0` |
| Токены | Token-2022 через `anchor_spl::token_interface`, переводы только `transfer_checked` |

TypeScript-клиент не нужен: все тесты написаны на Rust + LiteSVM, `@solana/web3.js` не используется.

## Как запустить

Из корня чистого checkout ветки `task/03-escrow`:

```bash
anchor build --ignore-keys
cargo test --workspace --locked
```

`anchor build` собирает обе программы в `target/deploy/` (`escrow.so`, `solana_level_1_token_starter.so`),
тесты загружают их в LiteSVM. Флаг `--ignore-keys` нужен, потому что program keypair намеренно не хранится
в репозитории; `declare_id!` и `Anchor.toml` уже содержат публичные адреса программ.

Только escrow: `anchor build --ignore-keys -p escrow && cargo test -p escrow --locked`.

## Результаты тестов

`anchor build --ignore-keys` завершается без ошибок и предупреждений. `cargo test --workspace --locked`:

```
escrow:
  unittests src/lib.rs            test result: ok. 1 passed; 0 failed
  tests/lifecycle.rs              test result: ok. 6 passed; 0 failed
  tests/negative.rs               test result: ok. 27 passed; 0 failed

solana-level-1-token-starter:
  unittests src/lib.rs            test result: ok. 1 passed; 0 failed
  tests/burn_tokens.rs            test result: ok. 15 passed; 0 failed
  tests/create_token.rs           test result: ok. 3 passed; 0 failed
  tests/create_token_account.rs   test result: ok. 3 passed; 0 failed
  tests/mint_tokens.rs            test result: ok. 3 passed; 0 failed
  tests/negative_scenarios.rs     test result: ok. 10 passed; 0 failed
  tests/transfer_tokens.rs        test result: ok. 4 passed; 0 failed
```

Escrow: 33 интеграционных теста (6 позитивных, 27 негативных). Вместе с заданиями 1 и 2 — 71 интеграционный тест.

## Архитектура escrow

```
programs/escrow/
├── src/
│   ├── lib.rs                     # 4 инструкции
│   ├── state.rs                   # EscrowState, EscrowStatus, seeds
│   ├── error.rs                   # EscrowError (6000–6007)
│   └── instructions/
│       ├── initialize.rs
│       ├── deposit.rs
│       ├── release.rs
│       ├── cancel.rs
│       └── shared.rs              # проверка расширений mint, transfer_checked и close из vault
└── tests/
    ├── common/mod.rs              # LiteSVM fixture: mint, ATA, builders, snapshot состояния
    ├── lifecycle.rs               # позитивные end-to-end сценарии
    └── negative.rs                # негативные сценарии
```

Program ID: `CVQ9SrCpXL3G9YcddaaeswvH1fveScLur4LijjJvvtSB`.

### Аккаунты сделки

| Аккаунт | Адрес | Владелец | Назначение |
|---|---|---|---|
| `EscrowState` | PDA `["escrow", sender, deal_id (u64 LE)]` | escrow program | параметры и статус сделки |
| vault | PDA `["vault", escrow]` | token program сделки | token account с `mint = escrow.mint`, `authority = escrow` |
| ATA receiver | ATA(receiver, mint, token program) | token program | получает токены при `release` |

```rust
pub struct EscrowState {
    pub sender: Pubkey,
    pub receiver: Pubkey,
    pub mint: Pubkey,
    pub amount: u64,
    pub deal_id: u64,
    pub bump: u8,        // bump PDA состояния
    pub vault_bump: u8,  // bump PDA vault
    pub status: EscrowStatus, // Created | Funded | Released | Cancelled
}
```

Vault — отдельный token account на PDA конкретной сделки. Его адрес выводится из адреса `EscrowState`,
поэтому у каждой сделки свой vault, а создать его может только программа (подпись PDA есть только у неё).
Authority vault — PDA состояния, поэтому переводы из vault подписывает только сама программа через `signer seeds`.

### State machine

```
             initialize                deposit                  release
  (нет) ───────────────▶ Created ───────────────▶ Funded ───────────────▶ Released ─▶ state и vault закрыты
                            │                        │
                            │ cancel                 │ cancel
                            ▼                        ▼
                        Cancelled ◀──────────────────┘ ─▶ токены возвращены sender, state и vault закрыты
```

| Инструкция | Кто подписывает | Из статуса | В статус | Что происходит с токенами | Ошибка при неверном статусе |
|---|---|---|---|---|---|
| `initialize(deal_id, amount)` | sender | аккаунта нет | `Created` | создаётся пустой vault | `init` падает, если сделка с этим `deal_id` уже открыта |
| `deposit()` | sender | `Created` | `Funded` | ровно `amount` sender → vault, `transfer_checked` | `DealNotCreated` (6002) |
| `release()` | sender | `Funded` | `Released` | весь vault → ATA receiver, `transfer_checked`; vault и state закрыты | `DealNotFunded` (6003) |
| `cancel()` | sender | `Created` или `Funded` | `Cancelled` | весь vault → sender, `transfer_checked`; vault и state закрыты | `DealAlreadyFinished` (6004) |

`Released` и `Cancelled` — конечные статусы: та же инструкция закрывает `EscrowState` (`close = sender`)
и vault (`close_account`), rent обоих аккаунтов возвращается sender. Повторный `release`/`cancel`/`deposit`
после закрытия отклоняется Anchor с `AccountNotInitialized` (3012). Каждый переход выполняется один раз.

### Account constraints

| Инструкция | Аккаунт | Constraints |
|---|---|---|
| все | `token_program` | `Interface<TokenInterface>`: только Token Program или Token-2022, иначе `InvalidProgramId` (3008) |
| все | `mint` | `InterfaceAccount<Mint>`, `mint::token_program = token_program` |
| `initialize` | `sender` | `Signer`, `mut` (платит rent) |
| | `receiver` | `SystemAccount`; `receiver != sender` → `ReceiverIsSender` (6001) |
| | `escrow` | `init`, seeds `["escrow", sender, deal_id]`, bump сохраняется в state |
| | `vault` | `init`, seeds `["vault", escrow]`, `token::mint = mint`, `token::authority = escrow`, `token::token_program` |
| | handler | `amount > 0` → `AmountMustBePositive` (6000); расширения mint проверяются (см. threat model) |
| `deposit` | `sender` | `Signer` |
| | `escrow` | seeds + `bump = escrow.bump`, `has_one = sender`, `has_one = mint`, `status == Created` |
| | `sender_token_account` | `token::mint = mint`, `token::authority = sender`, `token::token_program` |
| | `vault` | seeds + `bump = escrow.vault_bump`, `token::mint`, `token::authority = escrow`, `token::token_program` |
| | handler | баланс ≥ amount → иначе `InsufficientBalance` (6005); после CPI vault вырос ровно на amount → иначе `DepositAmountMismatch` (6006) |
| `release` | `sender` | `Signer`, `mut` (получает rent) |
| | `receiver` | `SystemAccount`, `has_one = receiver` в escrow |
| | `escrow` | seeds + bump, `has_one = sender`, `has_one = receiver`, `has_one = mint`, `status == Funded`, `close = sender` |
| | `vault` | как в `deposit` |
| | `receiver_token_account` | `associated_token::mint = mint`, `associated_token::authority = receiver`, `associated_token::token_program` |
| `cancel` | `sender` | `Signer`, `mut` |
| | `escrow` | seeds + bump, `has_one = sender`, `has_one = mint`, `status ∈ {Created, Funded}`, `close = sender` |
| | `vault` | как в `deposit` |
| | `sender_token_account` | `token::mint = mint`, `token::authority = sender`, `token::token_program` |

`UncheckedAccount` не используется. Все переводы — `token_interface::transfer_checked` с `decimals` из mint.

### Коды ошибок escrow

| Код | Ошибка | Когда |
|---|---|---|
| 6000 | `AmountMustBePositive` | `initialize` с `amount = 0` |
| 6001 | `ReceiverIsSender` | receiver совпадает с sender |
| 6002 | `DealNotCreated` | `deposit` не из `Created` |
| 6003 | `DealNotFunded` | `release` не из `Funded` |
| 6004 | `DealAlreadyFinished` | `cancel` из конечного статуса |
| 6005 | `InsufficientBalance` | у sender меньше `amount` |
| 6006 | `DepositAmountMismatch` | vault получил не ровно `amount` |
| 6007 | `UnsupportedMintExtension` | mint с опасным расширением Token-2022 |

## Threat model

| Угроза | Защита | Тест |
|---|---|---|
| Кто-то кроме sender выпускает, отменяет или вносит | `Signer` + seeds PDA от ключа sender + `has_one = sender` | `receiver_cannot_release`, `stranger_cannot_cancel`, `*_without_sender_signature_is_rejected` |
| Подмена receiver при `release` | `has_one = receiver`, ATA строго `associated_token::authority = receiver` | `release_to_other_receiver_is_rejected`, `release_to_token_account_not_owned_by_receiver_is_rejected` |
| Подмена mint | `has_one = mint`, `token::mint` на всех token accounts | `deposit_with_other_mint_is_rejected`, `release_with_other_mint_is_rejected`, `deposit_from_token_account_of_other_mint_is_rejected` |
| Подмена token program | `Interface<TokenInterface>` + `mint::token_program` / `token::token_program` | `deposit_with_wrong_token_program_is_rejected`, `initialize_with_non_token_program_is_rejected` |
| Общий vault / чужой vault | vault — PDA `["vault", escrow]` с `authority = escrow`; seeds проверяются в каждой инструкции | `deals_have_unique_state_and_vault`, `release_with_vault_of_another_deal_is_rejected` |
| Повторное завершение (double release / cancel) | state и vault закрываются в той же инструкции; статус проверяется constraint | `release_twice_is_rejected`, `cancel_after_release_is_rejected`, `release_after_cancel_is_rejected`, `cancel_twice_is_rejected` |
| Повторный `deal_id` при открытой сделке | `init` на PDA `["escrow", sender, deal_id]` | `initialize_same_deal_id_twice_is_rejected`, `initialize_same_deal_id_over_funded_deal_is_rejected` |
| Нулевая сумма, недостаточный баланс | `require!` в `initialize` и `deposit` | `initialize_with_zero_amount_is_rejected`, `deposit_with_insufficient_balance_is_rejected` |
| Блокировка сделки чужими токенами в vault | `release`/`cancel` переводят весь баланс vault, поэтому vault всегда закрывается | `tokens_sent_to_vault_cannot_block_release` |
| Front-run создания vault | vault — PDA программы, создать его заранее может только сама программа | — (свойство PDA) |
| Расширения Token-2022, позволяющие забрать или удержать токены vault (`PermanentDelegate`, `TransferHook`, `TransferFeeConfig`, `DefaultAccountState`, `NonTransferable`, `Pausable`, confidential transfer и другие) | в `initialize` разрешены только `MetadataPointer`, `TokenMetadata`, `Group*`, `MintCloseAuthority`; остальные → 6007. В `deposit` проверяется, что vault получил ровно `amount` | `initialize_with_permanent_delegate_mint_is_rejected` |
| Возврат refund на чужой счёт | `cancel`: `token::authority = sender` у счёта возврата | `cancel_refund_to_foreign_token_account_is_rejected` |

Остаточные риски, которые программа закрыть не может:

- freeze authority mint может заморозить vault или ATA receiver; тогда `release`/`cancel` упадут, пока счёт не разморозят. Это свойство самого токена: доверие к эмитенту остаётся на пользователе.
- receiver должен иметь ATA для mint до `release`; если ATA нет, `release` отклоняется, и sender может создать ATA или отменить сделку.
- после закрытия сделки тот же `deal_id` можно использовать снова: это новая сделка с новым state и пустым vault, старые токены и статус к ней не переходят.

## Тесты escrow

Все тесты используют свежий `LiteSVM`, реальные программы Token-2022, Token и Associated Token из LiteSVM
и ключи `Keypair::new()` в памяти. Комиссии платит отдельный fee payer, поэтому баланс SOL sender меняется
только на rent, и тест проверяет, что rent вернулся полностью.

В негативных тестах `assert_rejected` сравнивает точный код ошибки (`InstructionError(0, Custom(code))` и строку
`Error Number` в логах), а затем побайтно сравнивает state, vault, оба кошелька, оба token account и mint
до и после отказа.

### Позитивные (`lifecycle.rs`)

| Тест | Что проверяется |
|---|---|
| `release_end_to_end` | initialize: поля state, адреса и bump PDA, vault (mint, authority = PDA, token program, 0); deposit: `Funded`, балансы; release: receiver +amount, vault и state закрыты, supply неизменен, SOL sender вернулся до копейки |
| `cancel_end_to_end_after_deposit` | токены вернулись sender, receiver 0, vault и state закрыты, rent вернулся |
| `cancel_before_deposit_closes_empty_deal` | отмена из `Created` |
| `deals_have_unique_state_and_vault` | у разных `deal_id` и разных sender разные PDA; release одной сделки не трогает другую |
| `tokens_sent_to_vault_cannot_block_release` | посторонний перевод в vault не мешает release |
| `release_works_with_legacy_token_program` | тот же сценарий на классическом Token Program через `token_interface` |

### Негативные (`negative.rs`)

| Класс ошибки | Тест | Ожидаемая ошибка |
|---|---|---|
| нулевая сумма | `initialize_with_zero_amount_is_rejected` | `AmountMustBePositive` (6000) |
| receiver = sender | `initialize_with_sender_as_receiver_is_rejected` | `ReceiverIsSender` (6001) |
| повторный `deal_id` | `initialize_same_deal_id_twice_is_rejected` | System `AccountAlreadyInUse` (Custom 0) |
| | `initialize_same_deal_id_over_funded_deal_is_rejected` | System `AccountAlreadyInUse` (Custom 0) |
| повторное завершение / неверный статус | `deposit_twice_is_rejected` | `DealNotCreated` (6002) |
| | `release_before_deposit_is_rejected` | `DealNotFunded` (6003) |
| | `release_twice_is_rejected` | `AccountNotInitialized` (3012) |
| | `cancel_after_release_is_rejected` | `AccountNotInitialized` (3012) |
| | `release_after_cancel_is_rejected` | `AccountNotInitialized` (3012) |
| | `cancel_twice_is_rejected` | `AccountNotInitialized` (3012) |
| | `deposit_after_cancel_is_rejected` | `AccountNotInitialized` (3012) |
| подмена mint | `deposit_with_other_mint_is_rejected` | `ConstraintHasOne` (2001) |
| | `deposit_from_token_account_of_other_mint_is_rejected` | `ConstraintTokenMint` (2014) |
| | `release_with_other_mint_is_rejected` | `ConstraintHasOne` (2001) |
| | `initialize_with_permanent_delegate_mint_is_rejected` | `UnsupportedMintExtension` (6007) |
| подмена receiver | `release_to_other_receiver_is_rejected` | `ConstraintHasOne` (2001) |
| | `release_to_token_account_not_owned_by_receiver_is_rejected` | `ConstraintTokenOwner` (2015) |
| подмена vault | `release_with_vault_of_another_deal_is_rejected` | `ConstraintSeeds` (2006) |
| неверный signer | `receiver_cannot_release` | `ConstraintSeeds` (2006) |
| | `stranger_cannot_cancel` | `ConstraintSeeds` (2006) |
| | `release_without_sender_signature_is_rejected` | `AccountNotSigner` (3010) |
| | `cancel_without_sender_signature_is_rejected` | `AccountNotSigner` (3010) |
| | `initialize_without_sender_signature_is_rejected` | `AccountNotSigner` (3010) |
| | `cancel_refund_to_foreign_token_account_is_rejected` | `ConstraintTokenOwner` (2015) |
| недостаточный баланс | `deposit_with_insufficient_balance_is_rejected` | `InsufficientBalance` (6005) |
| неверный token program | `deposit_with_wrong_token_program_is_rejected` | `ConstraintMintTokenProgram` (2022) |
| | `initialize_with_non_token_program_is_rejected` | `InvalidProgramId` (3008) |

Коды Anchor в тестах берутся из `anchor_lang::error::ErrorCode`, а не записаны числами.

---

# Токен-программа `solana-level-1-token-starter` (задания 1 и 2)

### Инструкция `burn_tokens`

```rust
#[derive(Accounts)]
pub struct BurnTokens<'info> {
    pub authority: Signer<'info>,
    #[account(mut, mint::token_program = token_program)]
    pub mint: InterfaceAccount<'info, Mint>,
    #[account(
        mut,
        token::mint = mint,
        token::authority = authority,
        token::token_program = token_program,
    )]
    pub source: InterfaceAccount<'info, TokenAccount>,
    pub token_program: Interface<'info, TokenInterface>,
}
```

Handler проверяет `amount > 0` и `source.amount >= amount`, затем вызывает
`token_interface::burn_checked` с `decimals`, взятыми из mint.

#### Account constraints

| Аккаунт | Тип / constraint | Что гарантирует | Ошибка при нарушении |
|---|---|---|---|
| `authority` | `Signer` | владелец подписал транзакцию | `AccountNotSigner` (3010) |
| `mint` | `InterfaceAccount<Mint>`, `mut` | это настоящий mint Token Program или Token-2022 | `AccountOwnedByWrongProgram` (3007) |
| | `mint::token_program = token_program` | mint принадлежит переданной token-программе | `ConstraintMintTokenProgram` (2022) |
| `source` | `InterfaceAccount<TokenAccount>`, `mut` | это настоящий token account | `AccountOwnedByWrongProgram` (3007) |
| | `token::mint = mint` | token account выпущен этим mint | `ConstraintTokenMint` (2014) |
| | `token::authority = authority` | сжигает только владелец аккаунта | `ConstraintTokenOwner` (2015) |
| | `token::token_program = token_program` | token account принадлежит той же token-программе | `ConstraintTokenTokenProgram` (2021) |
| `token_program` | `Interface<TokenInterface>` | только Token Program или Token-2022 | `InvalidProgramId` (3008) |
| — | `require!(amount > 0)` | нулевая сумма запрещена | `AmountMustBePositive` (6000) |
| — | `require!(source.amount >= amount)` | понятная ошибка программы вместо ошибки token-программы | `InsufficientBalance` (6002) |

`UncheckedAccount` не используется: каждый критичный аккаунт десериализуется и проверяется программой.
Mint authority не может сжечь чужие токены: сжигать может только владелец `source`.


### Структура тестов

```
programs/solana-level-1-token-starter/tests/
├── common/mod.rs            # общий LiteSVM-fixture, builders инструкций, чтение состояния, проверка ошибок
├── burn_tokens.rs           # задание 2
├── create_token.rs
├── create_token_account.rs
├── mint_tokens.rs
├── transfer_tokens.rs
└── negative_scenarios.rs
```

Каждый тест поднимает новый `LiteSVM`, поэтому тесты независимы и детерминированы.
Состояние mint и token account читается через `anchor_spl::token_interface::{Mint, TokenAccount}`,
то есть с учётом расширений Token-2022. Ключи создаются в памяти через `Keypair::new()`.

#### Тесты сжигания (`burn_tokens.rs`)

В каждом негативном тесте проверяется точный код ошибки (`InstructionError(0, Custom(code))` и строка
`Error Number` в логах), а затем то, что балансы Alice и Bob и supply остались прежними.

| Тест | Что проверяется | Ожидаемый результат |
|---|---|---|
| `burn_decreases_balance_and_supply_by_same_amount` | баланс и supply уменьшились ровно на `amount`; mint, owner, decimals не изменились | успех |
| `burn_entire_balance_leaves_zero` | сжигание всего баланса | баланс 0, supply 0 |
| `repeated_burns_accumulate` | несколько сжиганий подряд | баланс и supply уменьшились на сумму |
| `burn_only_touches_burner_account` | Bob сжигает свои токены, баланс Alice не меняется | supply = сумма балансов |
| `burn_zero_amount_is_rejected` | нулевая сумма | `AmountMustBePositive` (6000) |
| `burn_by_non_owner_is_rejected` | Bob пытается сжечь токены Alice | `ConstraintTokenOwner` (2015) |
| `mint_authority_cannot_burn_holder_tokens` | mint authority пытается сжечь токены Alice | `ConstraintTokenOwner` (2015) |
| `burn_authority_must_sign` | правильный authority без подписи | `AccountNotSigner` (3010) |
| `burn_from_account_of_other_mint_is_rejected` | source выпущен другим mint | `ConstraintTokenMint` (2014) |
| `burn_with_mismatched_mint_account_is_rejected` | передан другой mint для source | `ConstraintTokenMint` (2014) |
| `burn_above_balance_is_rejected` | сумма больше баланса | `InsufficientBalance` (6002) |
| `burn_from_empty_account_is_rejected` | сжигание с пустого аккаунта | `InsufficientBalance` (6002) |
| `burn_with_wrong_token_program_is_rejected` | mint в Token-2022, передан legacy Token Program | `ConstraintMintTokenProgram` (2022) |
| `burn_with_non_token_program_is_rejected` | вместо token-программы передан System Program | `InvalidProgramId` (3008) |
| `rejected_burn_does_not_block_valid_burn` | после отказа владелец успешно сжигает | состояние меняется только после успешного сжигания |

#### Позитивные тесты первого задания

| Файл | Тест | Что проверяется |
|---|---|---|
| `create_token.rs` | `creates_token_2022_mint` | владелец mint = Token-2022, `is_initialized`, `decimals = 6`, `supply = 0`, mint authority и freeze authority = `authority` |
| | `creates_mint_with_requested_decimals` | `decimals` 0 и 9 сохраняются как переданы |
| | `cannot_create_same_mint_twice` | повторный `init` того же mint отклоняется |
| `create_token_account.rs` | `creates_associated_token_account` | адрес = ATA(owner, mint, Token-2022), владелец аккаунта = Token-2022, `owner`, `mint`, `amount = 0`, нет delegate, supply не меняется |
| | `owner_does_not_need_to_sign` | payer создаёт ATA для другого владельца |
| | `cannot_create_same_token_account_twice` | повторный `init` ATA отклоняется |
| `mint_tokens.rs` | `mints_to_recipient_and_increases_supply` | баланс получателя и supply растут ровно на сумму |
| | `repeated_mints_accumulate` | несколько выпусков суммируются |
| | `supply_equals_sum_of_balances_across_recipients` | supply = сумма балансов двух получателей |
| `transfer_tokens.rs` | `moves_tokens_between_accounts_without_changing_supply` | source −amount, destination +amount, supply неизменен |
| | `transfers_entire_balance` | перевод всего баланса |
| | `transfers_back_and_forth` | переводы в обе стороны, сумма балансов = supply |
| | `transfer_above_balance_fails_and_changes_nothing` | перевод больше баланса отклоняется, состояние прежнее |

#### Негативные сценарии первого задания (`negative_scenarios.rs`)

Каждый тест проверяет точный код ошибки (`InstructionError(0, Custom(code))` и строку `Error Number` в логах)
и то, что балансы и supply остались прежними.

| Сценарий | Тест | Ожидаемая ошибка |
|---|---|---|
| нулевая сумма | `mint_zero_amount_is_rejected` | `AmountMustBePositive` (6000) |
| | `transfer_zero_amount_is_rejected` | `AmountMustBePositive` (6000) |
| неверный authority | `mint_with_wrong_authority_is_rejected` | `ConstraintMintMintAuthority` (2016) |
| | `transfer_signed_by_non_owner_is_rejected` | `ConstraintTokenOwner` (2015) |
| | `mint_authority_cannot_move_holder_tokens` | `ConstraintTokenOwner` (2015) |
| | `authority_must_sign` | `AccountNotSigner` (3010) |
| другой mint | `mint_to_account_of_other_mint_is_rejected` | `ConstraintTokenMint` (2014) |
| | `transfer_to_account_of_other_mint_is_rejected` | `ConstraintTokenMint` (2014) |
| | `transfer_with_mismatched_mint_account_is_rejected` | `ConstraintTokenMint` (2014) |
| одинаковые source/destination | `transfer_to_same_account_is_rejected` | `ConstraintDuplicateMutableAccount` (2040) |

Коды Anchor в тестах берутся из `anchor_lang::error::ErrorCode`, а не записаны числами.

#### Наблюдение: одинаковые source/destination

В программе есть собственная проверка `source.key() != destination.key()` с ошибкой
`SourceEqualsDestination` (6001). В Anchor 1.1.2 до неё дело не доходит: фреймворк сам
отклоняет один и тот же writable-аккаунт, переданный дважды, с ошибкой
`ConstraintDuplicateMutableAccount` (2040). Тест фиксирует фактическое поведение.
Проверка 6001 остаётся в программе как дополнительная защита.

### Архитектура программы

- `create_token(decimals)` — создаёт mint через `init` с `mint::token_program`; authority и freeze authority — подписант `authority`.
- `create_token_account()` — создаёт associated token account для `owner` (подпись владельца не нужна, платит `payer`).
- `mint_tokens(amount)` — `mint_to` через CPI; `require!(amount > 0)`, constraints `mint::authority` и `token::mint`.
- `transfer_tokens(amount)` — `transfer_checked` с `decimals` из mint; `require!(amount > 0)`, constraints `token::authority`, `token::mint`, разные source/destination.
- `burn_tokens(amount)` — `burn_checked` с `decimals` из mint; `require!(amount > 0)`, `require!(source.amount >= amount)`, constraints `token::authority`, `token::mint`, `mint::token_program` и `token::token_program`.

## Безопасность

- В репозитории нет keypair, seed phrase и `.env`. `.gitignore` исключает `/target` (там `anchor build` создаёт локальные program keypair обеих программ), `/.anchor`, `/.keys` и все `*.json`.
- Тестовые ключи генерируются в памяти через `Keypair::new()` и нигде не сохраняются.
- `init_if_needed` не используется.
- Подробнее — в [SECURITY.md](SECURITY.md).
