# Solana Level 1 Token Starter — задание `task/02-burn`

Решение задания 2 курса Superteam KZ: инструкция `burn_tokens` через CPI `burn_checked` и её тесты на Rust + LiteSVM.
Ветка `task/02-burn` продолжает `task/01-tests`, поэтому тесты первого задания тоже на месте.
Исходный starter: [SuperteamKZ/education](https://github.com/SuperteamKZ/education) (`main` @ `25fadb0`).

Что добавлено во втором задании:

- `src/instructions/burn_tokens.rs` — инструкция `burn_tokens(amount)`;
- ошибка `InsufficientBalance` (6002) в `src/error.rs`;
- `tests/burn_tokens.rs` — 15 тестов сжигания;
- этот README.

## Инструкция `burn_tokens`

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

### Account constraints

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

## Версии

| Компонент | Версия |
|---|---|
| Anchor CLI и crates (`anchor-lang`, `anchor-spl`) | `1.1.2` |
| Solana CLI / `cargo-build-sbf` (Agave) | `3.1.10` (platform-tools `v1.52`) |
| Rust (`rust-toolchain.toml`) | `1.89.0` |
| LiteSVM | `0.10.0` |
| Token program для нового токена | Token-2022 через `anchor_spl::token_interface` |

## Как запустить

Из корня чистого checkout ветки `task/02-burn`:

```bash
anchor build --ignore-keys
cargo test --workspace --locked
```

`anchor build` кладёт программу в `target/deploy/solana_level_1_token_starter.so`, тесты загружают её в LiteSVM.
Флаг `--ignore-keys` нужен, потому что program keypair намеренно не хранится в репозитории.

## Ожидаемый результат

`anchor build --ignore-keys` завершается без ошибок. `cargo test --workspace --locked` выводит:

```
running 1 test          (unittests src/lib.rs)
test result: ok. 1 passed; 0 failed

running 15 tests        (tests/burn_tokens.rs)
test result: ok. 15 passed; 0 failed

running 3 tests         (tests/create_token.rs)
test result: ok. 3 passed; 0 failed

running 3 tests         (tests/create_token_account.rs)
test result: ok. 3 passed; 0 failed

running 3 tests         (tests/mint_tokens.rs)
test result: ok. 3 passed; 0 failed

running 10 tests        (tests/negative_scenarios.rs)
test result: ok. 10 passed; 0 failed

running 4 tests         (tests/transfer_tokens.rs)
test result: ok. 4 passed; 0 failed
```

Итого 38 интеграционных тестов (15 на сжигание и 23 из первого задания) и 1 автогенерированный unit-тест `test_id`.

## Структура тестов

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

### Тесты сжигания (`burn_tokens.rs`)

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

### Позитивные тесты первого задания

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

### Негативные сценарии первого задания (`negative_scenarios.rs`)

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

### Наблюдение: одинаковые source/destination

В программе есть собственная проверка `source.key() != destination.key()` с ошибкой
`SourceEqualsDestination` (6001). В Anchor 1.1.2 до неё дело не доходит: фреймворк сам
отклоняет один и тот же writable-аккаунт, переданный дважды, с ошибкой
`ConstraintDuplicateMutableAccount` (2040). Тест фиксирует фактическое поведение.
Проверка 6001 остаётся в программе как дополнительная защита.

## Архитектура программы

- `create_token(decimals)` — создаёт mint через `init` с `mint::token_program`; authority и freeze authority — подписант `authority`.
- `create_token_account()` — создаёт associated token account для `owner` (подпись владельца не нужна, платит `payer`).
- `mint_tokens(amount)` — `mint_to` через CPI; `require!(amount > 0)`, constraints `mint::authority` и `token::mint`.
- `transfer_tokens(amount)` — `transfer_checked` с `decimals` из mint; `require!(amount > 0)`, constraints `token::authority`, `token::mint`, разные source/destination.
- `burn_tokens(amount)` — `burn_checked` с `decimals` из mint; `require!(amount > 0)`, `require!(source.amount >= amount)`, constraints `token::authority`, `token::mint`, `mint::token_program` и `token::token_program`.

## Безопасность

- В репозитории нет keypair, seed phrase и `.env`. `.gitignore` исключает `/target` (там `anchor build` создаёт локальный program keypair), `/.anchor`, `/.keys` и все `*.json`.
- Тестовые ключи генерируются в памяти и нигде не сохраняются.
- Подробнее — в [SECURITY.md](SECURITY.md).
