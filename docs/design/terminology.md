# Terminology

Korean ↔ English mapping for finance terms, one English form per term. How
Korean terms appear in docs and code: `.moru/rules/language.md`. Add a row
before introducing a new term.

| Korean | English (used in code and docs) | Context |
|---|---|---|
| 스텝다운 | step-down (autocallable) | Autocallable with decreasing early-redemption barriers |
| 조기상환 | early redemption (autocall) | Structured product event |
| 낙인 | knock-in | Barrier event |
| 녹아웃 | knock-out | Barrier event |
| 전환사채 (CB) | convertible bond (CB) | Hybrid security |
| 영업일 | business day | Calendars |
| 휴일 | holiday | Calendars: a day closed besides the weekend rule |
| 이자계산방식 | day-count convention | Accrual |
| 보유비용 | cost of carry | Generalized BSM parameter `b` |
| 선도가격 | forward price | Price agreed now for delivery at `T`: `F = S·e^(bT)` under a cost of carry `b` |
| 배당수익률 | dividend yield | Merton model, `b = r − q` |
| 콜옵션 / 풋옵션 | call / put | Option type |
| 디지털옵션 | digital option | Pays at expiry if it expires in the money, nothing otherwise: one unit of currency (cash-or-nothing) or of the underlying (asset-or-nothing); also binary option |
| | cash-or-nothing | Digital paying one unit of currency |
| | asset-or-nothing | Digital paying one unit of the underlying |
| 무위험이자율 | risk-free rate | Discounting |
| 할인 시간 | discount time | Time in years on the discount clock: the clock of discounting and of curve node times |
| 분산 시간 | variance time | Time in years over which volatility accrues; on a trading-day clock, business days over an annualization basis |
| 할인계수 | discount factor | `P(t)`: the value now of one unit paid at time `t` |
| 할인곡선 | discount curve | Discount factors at node times, interpolated between them |
| 배당곡선 | dividend curve | `e^(−q(t)·t)` at node times: its zero rate is the continuous dividend yield `q(t)` |
| 시장 스냅샷 | market snapshot | The observables one underlying is priced from at one valuation date |
| 유한차분법 (FDM) | finite differences (FDM) | Grid engine: backward induction on a grid in the log spot |
| 격자 | grid | The spot nodes and time steps of a finite-difference price |
| 크랭크–니콜슨 | Crank–Nicolson | Time stepping averaging the explicit and implicit steps; second order |
| | cell average | A node's payoff at expiry averaged over its cell, uniformly in the log spot within half a step either side |
| | Rannacher steps | Fully implicit half steps back from expiry and each earlier event that damp Crank–Nicolson's oscillations from a non-smooth payoff or event rule |
| 기하 브라운 운동 (GBM) | geometric Brownian motion (GBM) | Model of one underlying with constant volatility and curve rates |
| 분석적 어댑터 | analytic adaptor | Prices a resolved product through a Tier K closed form, mapping the two clocks onto its one time |
| 평가일 | valuation date | The date a snapshot is valued at, from which every model time is measured |
| 제로금리 | zero rate | Continuously compounded `r(t) = −ln P(t)/t` |
| 선도금리 | forward rate | Continuously compounded rate between two times implied by a curve: `(ln P(s) − ln P(e))/(e − s)` |
| 내재 변동성 | implied volatility | The volatility at which a model's price equals a given option price |
| 내재가치 | intrinsic value | The value of exercising now, on the forward: `max(F − K, 0)` for a call, `max(K − F, 0)` for a put, discounted |
| 가격 봉 | price bar | The open, high, low and close of one sampling period (`estimate::Bar`) |
| 변동성 | volatility | Standard deviation of log returns, per year unless a per-period value is stated |
| 수익률 | return | Per sampling period, simple or log as the caller computes it |
| 연율화 | annualization | Scaling a per-period statistic by a caller-supplied number of periods per year |
| 왜도 | skewness | Third standardized moment of a return series |
| 초과 첨도 | excess kurtosis | Fourth standardized moment minus 3 (normal = 0); raw kurtosis is never used in the API |
| 샤프 지수 | Sharpe ratio | Mean excess return over its standard deviation, per period |
| 확률적 샤프 지수 | probabilistic Sharpe ratio (PSR) | Probability that the true Sharpe ratio exceeds a benchmark |
| 디플레이티드 샤프 지수 | deflated Sharpe ratio (DSR) | PSR against the expected maximum Sharpe ratio of many trials |
| 기대 최대 샤프 지수 | expected maximum Sharpe ratio (`SR₀`) | The Sharpe ratio the best of `N` unskilled trials reaches by chance |
| 시행 | trial | One configuration of a strategy that was backtested, failed ones included |
| 백테스트 과적합 확률 | probability of backtest overfitting (PBO) | Estimated by combinatorially symmetric cross-validation (CSCV) |
| 블록 | block | A run of consecutive periods or observations taken as one unit: in CSCV, one of the `S` groups the returns are cut into (the source's submatrix); in a block bootstrap, a run copied into the resample together. Not a `Split` |
| 표본 내 / 표본 외 | in-sample / out-of-sample | CSCV: the half of the blocks a trial is selected on / the half it is ranked on |
| 최대 낙폭 | maximum drawdown | Largest peak-to-trough fall of an equity curve |
| 공분산 행렬 | covariance matrix | `k × k` covariances of `k` return series of one length, row-major; sample (`n − 1`) or exponentially weighted |
| 상관 행렬 | correlation matrix | The covariance matrix over the product of the two standard deviations, `1` on the diagonal |
| 축소 추정 | shrinkage | A covariance estimate pulled toward a structured target; the weight on the target is the shrinkage intensity `δ ∈ [0, 1]` |
| 위험 기여도 | risk contribution | An asset's share of the portfolio's variance, `wᵢ·(Σw)ᵢ / wᵀΣw`; the shares sum to one |
| 동일 위험 기여 (ERC) | equal risk contribution (ERC) | Positive weights summing to one under which every asset's risk contribution is `1/k` |
| 계층적 위험 균형 (HRP) | hierarchical risk parity (HRP) | Weights from single-linkage clustering of correlation distances, a quasi-diagonal order and recursive bisection by inverse-variance cluster variances |
| 변동성 목표화 | volatility targeting | Scaling a strategy by `σ*/σ̂ₜ`, its target volatility over its estimated one, capped at a maximum leverage |
| 시나리오 | scenario | Market inputs other than the base (spot, volatility, curves) at the same date and clock, repriced; a scenario grid moves the base by one shock on each of its axes |
| 충격 | shock | The move of one input in a scenario: relative (`x·(1 + s)`) or absolute (`x + s`) |
| 레버리지 | leverage | The multiple of a strategy's returns held; `1` holds the strategy as it is |
| 역변동성 가중 | inverse volatility | Weights proportional to `1/σᵢ`; ERC when every correlation is the same |
| 패널 | panel | Return series of several assets over the same periods, one series per asset |
| 감쇠 계수 | decay factor (`λ`) | The weight an exponentially weighted estimator keeps on its previous value; RiskMetrics' `λ` |
| 승률 | hit rate | Share of periods with a positive return |
| 전진 분석 | walk-forward | Train-then-test splits that move forward in time |
| 퍼지 k-겹 교차검증 | purged k-fold | Cross-validation that drops training observations whose labels overlap the test range, with an embargo after it |
| 블록 부트스트랩 | block bootstrap | Resampling of a series in blocks to keep its dependence (stationary, circular) |
| 리얼리티 체크 | Reality Check | White's bootstrap p-value of the best of many models against a benchmark, for data snooping |
| 상대 성과 | relative performance | A model's per-period performance minus the benchmark's (a return difference, or a loss difference with its sign turned), larger being better |
| 부트스트랩 반복 | bootstrap replication | One resample of a bootstrap; replication `i` of a seed takes random stream `i` |
| 다중 검정 | multiple testing | Corrections for testing many strategies at once (Benjamini–Hochberg) |
| 최소 백테스트 길이 | minimum backtest length (MinBTL) | Years of data below which the best of `N` unskilled trials is expected to reach a target Sharpe ratio by chance |
| 거짓 발견율 | false discovery rate (FDR) | The expected share of false rejections among all rejections; controlled at a level `q` by Benjamini–Hochberg |
| 유의확률 | p-value | The probability, under the null hypothesis, of a test statistic at least as extreme as the one observed |
| 시드 | seed | The key of a random stream; the same seed and stream id give the same draws |
| 난수 스트림 | random stream | `math::random::Philox`: the draws of one stream id under one seed, disjoint from every other random stream's; not the `stream` module of streaming indicators |
| 일괄 형식 | batch form | A kernel over a slice of inputs, one result per element, the same bits as the scalar calls |
| 스트리밍 지표 | streaming indicator | Indicator updated one observation at a time, with a slice form |
| 이동 합계 / 이동 평균 | rolling sum / rolling mean | Over the last `n` observations or a span of time |
| 시간 창 | time window | The observations within a span of time of the newest; `t − tᵢ < span` |
| 표준 점수 | z-score | `(x − mean) / standard deviation` of the newest observation against its window |
| 지수가중이동평균 (EWMA) | exponentially weighted moving average (EWMA) | Exponential decay of past observations; EWMA volatility decays squared returns |
| 지수이동평균 (EMA) | exponential moving average (EMA) | The EWMA of observed values (a price, an indicator), by its common name |
| 결정성 | determinism | Same inputs, same bits, on every run, build, thread count and supported target |
| 소르티노 지수 | Sortino ratio | Mean excess return over downside deviation, per period |
| 하방 편차 | downside deviation | `√(Σ min(r, 0)² / n)`: dispersion of the losses only |
| 칼마 지수 | Calmar ratio | Compound annual growth over maximum drawdown, over a stated span |
| 연복리 성장률 | compound annual growth rate (CAGR) | Growth per year that compounds to the curve's final equity |
| 낙폭 지속 기간 | drawdown duration | Consecutive periods an equity curve spends below its running peak |
| 단순 수익률 / 로그 수익률 | simple return / log return | `P₁/P₀ − 1` / `ln(P₁/P₀)`: the kind of a return series |
| 반감기 | half-life | Time over which an observation's weight in an exponential average halves |
| | state parts | The plain values a streaming indicator's state reads out as (`parts`) and is rebuilt from exactly (`from_parts`); not a market snapshot |
| 평활 계수 | smoothing factor | The weight `α` of the newest observation in an EMA |
| 엠바고 | embargo | Observations skipped after a test range before training resumes |
| 레이블 기간 | label horizon | How many observations after `i` the label of `i` uses |
| 학습 구간 / 검증 구간 | training range / test range | Index ranges of a split |
| 위험가치 | value at risk (VaR) | Loss exceeded with probability `α`: the `α`-quantile of the returns, negated, so a loss is positive; estimated from the series (historical) or from its moments (Cornish–Fisher) |
| 기대손실 | expected shortfall (ES) | Mean loss in the worst `α` share of outcomes: from the series (historical, Acerbi–Tasche, the boundary outcome counted in part) or from its moments (Cornish–Fisher) |
| 코니시–피셔 전개 | Cornish–Fisher expansion | A quantile corrected for skewness and excess kurtosis by a series around the normal quantile; the Cornish–Fisher (modified) value at risk and expected shortfall rest on it (Boudt, Peterson and Croux 2008) |
| 꼬리 확률 | tail probability (`α`) | The share of outcomes a value at risk or expected shortfall looks at, e.g. `0.05`; not the confidence level `1 − α` |
