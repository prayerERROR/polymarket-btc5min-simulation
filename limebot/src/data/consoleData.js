export const navItems = [
  { label: { zh: '首页', en: 'Dashboard' }, to: '/dashboard' },
  { label: { zh: '跟单', en: 'Config' }, to: '/config/simple', activePrefixes: ['/config'] },
  { label: { zh: '任务', en: 'Tasks' }, to: '/tasks' },
  { label: { zh: '钱包', en: 'Wallets' }, to: '/wallet' },
  { label: { zh: '聪明钱', en: 'Smart Money' }, to: '/smart-money' },
  { label: { zh: '返佣', en: 'Affiliate' }, to: '/referrals' },
]

export const summaryMetrics = [
  { title: '总持仓价值', value: '$18,420', meta: '含未结算 outcome token' },
  { title: '启用策略', value: '12', meta: '8 个普通 / 4 个 PRO' },
  { title: '今日跟单次数', value: '46', meta: '成功成交 38，跳过 8' },
  { title: '风控拦截', value: '11', meta: '高价、临近到期、深度不足' },
]

export const tradeStats = [
  { title: '已实现利润 (30D)', value: '+1,284 USDC' },
  { title: '成交记录 (30D)', value: '312' },
  { title: '总交易量 (30D)', value: '92,400 USDC' },
]

export const activeStrategies = [
  {
    name: 'BTC 5m 正向 MVP',
    wallet: '0x91f4...a82b',
    status: '运行中',
    version: '普通配置',
    behavior: '买入开启 / 卖出关闭',
    amount: '固定 10 USDC',
    markets: 'BTC / ETH · 5m / 15m',
  },
  {
    name: 'ETH 15m Pro',
    wallet: '0x74cb...51c9',
    status: '运行中',
    version: 'Pro 配置',
    behavior: '买卖都跟 / 限价 FOK',
    amount: '跟随 35%，5-80 USDC',
    markets: 'ETH · 15m / 1h',
  },
  {
    name: '宏观事件观察',
    wallet: '0x2fb3...ef0a',
    status: '暂停中',
    version: 'Pro 配置',
    behavior: '只买入 / 触发式卖出',
    amount: '固定 25 USDC',
    markets: 'Macro / Politics',
  },
]

export const addressBook = [
  {
    alias: 'GatesOfSky',
    wallet: '0x91f4bb67d240713a3dcd5b1f99193212a82b',
    tag: 'BTC 5m',
    direction: '正向',
    version: '普通',
    status: '运行中',
    exposure: '账户 800 / 单市场 120 / 单 Outcome 80',
    cadence: '日 50 / 分 5',
    notes: '剩余时间小于 60 秒不跟',
  },
  {
    alias: 'Keyamba',
    wallet: '0x74cb97d8c1348ab13ca9289c3f315e051c9',
    tag: 'ETH 15m',
    direction: '反向',
    version: 'Pro',
    status: '运行中',
    exposure: '账户 1,500 / 单市场 180 / 单 Outcome 90',
    cadence: '日 80 / 分 6',
    notes: '盘口深度不足自动跳过',
  },
  {
    alias: 'Nagger',
    wallet: '0x2fb3c6e14b0e2932831132ecf4bb0e8fef0a',
    tag: 'Macro',
    direction: '正向',
    version: 'Pro',
    status: '暂停中',
    exposure: '账户 2,000 / 单市场 250 / 单 Outcome 120',
    cadence: '日 40 / 分 3',
    notes: '跟随原地址卖出开启',
  },
]

export const watchFeed = [
  '0x91f4...a82b 买入 BTC 5m YES，原价 0.52，系统按 0.54 上限检查盘口。',
  'ETH 15m 市场剩余时间 42 秒，触发风控规则，已跳过。',
  '0x74cb...51c9 卖出 ETH 15m YES，Pro 配置根据“跟随卖出”规则准备挂单。',
  'BTC 5m 市场深度不足，预计成交均价超出 0.02，系统记录为 skip_depth。',
]

export const simpleHighlights = [
  '方向和“不跟单”分开，不让用户猜开关语义。',
  '金额和价格完全拆开，统一用 USDC 讲金额，用 0.10 / 0.90 讲价格区间。',
  '默认只做 BTC / ETH 的 5m / 15m，先把监听、过滤和安全下单说明白。',
]

export const proHighlights = [
  '在普通版上补高级执行、卖出策略、冷却和地址级覆盖。',
  '支持更细的市场类型过滤、时间窗口和地址标签策略。',
  '仍然保持概念分层，不把金额、价格、滑点和限频混成一个区块。',
]

export const workflowSteps = [
  {
    title: '1. 监听原地址交易',
    body: '实时捕获目标地址在 Polymarket 的买卖动作，识别市场、方向、价格和成交金额。',
  },
  {
    title: '2. 先走过滤器',
    body: '依次检查市场类型、价格区间、剩余时间、盘口深度、账户风险和频率限制。',
  },
  {
    title: '3. 生成跟单指令',
    body: '按普通或 PRO 配置生成固定金额、比例金额或高级执行模板的下单参数。',
  },
  {
    title: '4. 记录结果和失败原因',
    body: '无论成交、跳过还是失败，都落一条可解释的执行记录，方便回看和调参。',
  },
]
