# Notes

A paragraph long enough to show the reading measure. A paragraph long enough to show the reading measure. A paragraph long enough to show the reading measure. A paragraph long enough to show the reading measure. A paragraph long enough to show the reading measure. A paragraph long enough to show the reading measure. A paragraph long enough to show the reading measure. A paragraph long enough to show the reading measure.

### Third

#### Fourth

```ts
const wide =
  "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx";
```

```ts
const short = 1;
```

```mermaid
graph TD
  A[Request] --> B{Tenant known?}
  B -->|yes| C[Token bucket]
  C --> D{Tokens left?}
  D -->|no| E{Credits left?}
  E -->|no| F[429 Retry-After]
  E -->|yes| G[Forward]
  D -->|yes| G
  B -->|no| H[Default quota]
  H --> G
```
