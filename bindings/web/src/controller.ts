import type { Attachment } from './client.js'
import type { Draft, Values } from './draft.js'
import { Session, englishStrings, type FieldState, type Names, type Proposal, type Strings } from './session.js'

/**
 * How the controller reaches the host's engine: functions, so a host calls its own routes with its own auth.
 * `LowlineClient` is one. `judge` and `fill` are optional — a host without a model leaves them out.
 */
export interface Transport {
  propose(form: string, id: string, values: Values): Promise<Proposal[]>
  settle(form: string, id: string, draft: Draft, saved?: Values): Promise<{ id: string; settledAt: string }>
  judge?(form: string, id: string, values: Values): Promise<Proposal[]>
  fill?(form: string, values: Values, text: string, attachments?: Attachment[]): Promise<Proposal[]>
}

/** What the form shows now, and values the form must put in its fields. */
export interface View {
  /** What each decided field shows: suggestions, a note, a decline. */
  fieldStates: Record<string, FieldState>
  /** Values to put in the fields now — a suggestion put in unasked, or an emptied field whose put-in value was turned down. */
  put: Values
}

/** A pending call to come back later, as `setTimeout` makes one. */
export interface Timers {
  set(run: () => void, ms: number): unknown
  clear(handle: unknown): void
}

export interface ControllerOptions {
  transport: Transport
  /** The form, by the name the host defined it under. */
  form: string
  /** How often a field's answer is held back to check it, from 0 to 1. */
  rate?: number
  /** How long the person's typing pauses before the decided fields are asked about again, in milliseconds (300). */
  delayMs?: number
  /** Whether a suggestion the engine allows to go in unasked is put in as the field's starting value. Off by default. */
  prefill?: boolean
  /** How often a suggestion's promise is shown beside it, from 0 (the default) to 1. */
  promiseRate?: number
  /** The words the form shows. */
  strings?: Strings
  /** What the form calls its fields and their values on screen, for the notes that name them. */
  names?: Names
  /** Called when the host's routes do not answer: the form is filled in by hand meanwhile. */
  onUnavailable?: (error: unknown) => void
  random?: () => number
  /** A steady clock in milliseconds; the record's times are read from it. */
  clock?: () => number
  timers?: Timers
}

const realTimers: Timers = {
  set: (run, ms) => setTimeout(run, ms),
  clear: (handle) => clearTimeout(handle as ReturnType<typeof setTimeout>),
}

/**
 * The order of a record being written, for a host that draws its own form: when to ask, which answer still counts,
 * taking and turning down, judging, and settling with the record's times. It touches no DOM — the host tells it what
 * the person did and draws what it says.
 *
 * ```ts
 * const form = new FormController({ transport: myRoutes, form: 'intake' })
 * form.subscribe(({ fieldStates, put }) => draw(fieldStates, put))
 * form.open('r-17', valuesNow)
 * input.oninput = () => form.changed(valuesNow())
 * saveButton.onclick = async () => { await myApi.save(valuesNow()); await form.settle({ values: valuesNow() }) }
 * ```
 */
export class FormController {
  private session?: Session
  private record = ''
  private current: Values = {}
  private states: Record<string, FieldState> = {}
  private listeners = new Set<(view: View) => void>()
  private asking?: unknown
  /** The newest ask; an answer to an older one is dropped. */
  private asked = 0
  private canJudge = true
  private closed = false

  /** How the host's engine is reached; a new one is used from the next call. */
  transport: Transport
  /** The form, by the name the host defined it under; a new one is used from the next call. */
  form: string
  /** How often a field's answer is held back to check it, from 0 to 1 — read when a record is opened. */
  rate: number
  private readonly delayMs: number
  private readonly random: () => number
  private readonly clock?: () => number
  private readonly timers: Timers
  private readonly onUnavailable?: (error: unknown) => void
  private prefillOn: boolean
  private promiseRateNow: number
  private stringsNow: Strings
  private namesNow: Names

  /** Who is writing, as an opaque id — one person, one id; not a name. Sent with the settle when set. */
  settledBy = ''
  /** The batch the record is written in, when several come at once from one source. Sent with the settle when set. */
  batch = ''

  constructor(options: ControllerOptions) {
    this.transport = options.transport
    this.form = options.form
    this.rate = options.rate ?? 0.05
    this.delayMs = options.delayMs ?? 300
    this.random = options.random ?? Math.random
    this.clock = options.clock
    this.timers = options.timers ?? realTimers
    this.onUnavailable = options.onUnavailable
    this.prefillOn = options.prefill ?? false
    this.promiseRateNow = options.promiseRate ?? 0
    this.stringsNow = options.strings ?? englishStrings
    this.namesNow = options.names ?? {}
  }

  /** Hears what the form shows each time it changes. Answers how to stop hearing. */
  subscribe(listener: (view: View) => void): () => void {
    this.listeners.add(listener)
    return () => this.listeners.delete(listener)
  }

  /** What each decided field shows now. */
  get fieldStates(): Record<string, FieldState> {
    return this.states
  }

  /** The values the controller last heard of, with what it put in. */
  get values(): Values {
    return { ...this.current }
  }

  /** The record being written, with its draft — or nothing before `open`. */
  get draft(): Draft | undefined {
    return this.session?.draft
  }

  set prefill(on: boolean) {
    this.prefillOn = on
    if (this.session) this.session.prefills = on
  }

  set promiseRate(rate: number) {
    this.promiseRateNow = rate
    if (this.session) this.session.promises = rate
  }

  set strings(strings: Strings) {
    this.stringsNow = strings
    if (this.session) this.session.strings = strings
  }

  set names(names: Names) {
    this.namesNow = names
    if (this.session) this.session.names = names
  }

  /**
   * Starts record `record`, opened holding `values` — taken before anything is suggested — and asks what to show.
   * `audit` is the probability the host drew this record with to be settled again by a second person (0: not audited).
   * An answer still coming for the record before is dropped.
   */
  open(record: string, values: Values = {}, audit = 0): Promise<void> {
    this.timers.clear(this.asking)
    this.asked++
    this.record = record
    this.current = { ...values }
    this.session = new Session(record, this.current, this.rate, this.random, this.stringsNow, this.clock, this.namesNow)
    this.session.prefills = this.prefillOn
    this.session.promises = this.promiseRateNow
    this.session.audit = audit
    this.states = {}
    this.emit({})
    return this.ask()
  }

  /** The form holds `values` now: the values that arrived are noted with the time, and the fields asked about again once typing pauses. */
  changed(values: Values): void {
    this.current = { ...values }
    this.session?.took(this.current)
    this.timers.clear(this.asking)
    this.asking = this.timers.set(() => void this.ask(), this.delayMs)
  }

  /** The person took `value` for `field` from what it showed. */
  pick(field: string, value: string): void {
    this.session?.picked(field)
    this.emit({ [field]: value })
    // A value taken is one the records can answer from: ask again, as after a value typed.
    this.changed({ ...this.current, [field]: value })
  }

  /** The person turned down what `field` showed. */
  decline(field: string): void {
    const empty = this.session?.decline(field, this.current) ?? false
    const { [field]: _, ...rest } = this.states
    this.states = rest
    if (empty) this.current = { ...this.current, [field]: '' }
    this.emit(empty ? { [field]: '' } : {})
  }

  /** Asks now what to show for the decided fields still open. An answer that comes after a newer ask's is dropped. */
  async ask(): Promise<void> {
    const session = this.session
    if (!session || this.closed) return
    this.timers.clear(this.asking)
    const ask = ++this.asked
    const values = { ...this.current }
    let proposals: Proposal[]
    try {
      proposals = await this.transport.propose(this.form, this.record, values)
    } catch (error) {
      if (ask === this.asked) this.onUnavailable?.(error)
      return
    }
    if (ask !== this.asked || session !== this.session || this.closed) return
    const shown = session.judged(proposals)
    const round = session.apply(shown, values)
    this.states = round.fieldStates
    const put = round.prefill
    if (Object.keys(put).length > 0) {
      this.current = { ...this.current, ...put }
      session.took(this.current)
    }
    this.emit(put)
    if (this.canJudge && this.transport.judge && !session.auditing) void this.judge(session, values, shown)
  }

  /**
   * Fills the record from `text` the person wrote and `attachments` they showed, through the host's model: each value
   * it gives is offered in its field for the person to take, never put in on its own.
   */
  async fill(text: string, attachments?: Attachment[]): Promise<void> {
    const session = this.session
    if (!session || !this.transport.fill || this.closed) return
    const proposals = await this.transport.fill(this.form, { ...this.current }, text, attachments)
    if (session !== this.session || this.closed) return
    this.states = session.applyFill(proposals)
    this.emit({})
    // The fields the writing did not fill keep what the records say of them.
    void this.ask()
  }

  /**
   * Settles the record holding `values` (by default the values last heard of), with the account of what was shown,
   * taken and turned down and when. `send: true` has the host save the values too; left false, the host stored the
   * record through its own API first and its engine learns it as stored. What is written next starts here.
   */
  async settle({ values, send = false }: { values?: Values; send?: boolean } = {}): Promise<{ id: string; settledAt: string }> {
    const session = this.session
    if (!session || !this.record) throw new Error('the controller settles a record it opened')
    const held = { ...(values ?? this.current) }
    this.timers.clear(this.asking)
    // An answer still coming was asked for the record before it was settled: what is written next does not take it.
    this.asked++
    session.took(held)
    session.beforeSave(this.settledBy || undefined, this.batch || undefined)
    const settled = await this.transport.settle(this.form, this.record, session.draft, send ? held : undefined)
    session.saved(held)
    this.current = held
    return settled
  }

  /** Drops the ask waiting for typing to pause; the record stays open. */
  cancel(): void {
    this.timers.clear(this.asking)
  }

  /** Stops: no more asks, and answers still coming are dropped. */
  close(): void {
    this.closed = true
    this.timers.clear(this.asking)
    this.listeners.clear()
  }

  /**
   * Asks the host to judge the fields of a round the records could not answer — apart from the round, since a model
   * takes longer — and asks again once it has, so the judgements are shown in their fields.
   */
  private async judge(session: Session, values: Values, round: Proposal[]): Promise<void> {
    const judge = this.transport.judge
    if (!judge) return
    const fields = session.toJudge(round)
    if (fields.length === 0) return
    const asked = round.filter((p) => fields.includes(p.field))
    let judged: Proposal[]
    try {
      judged = await judge.call(this.transport, this.form, this.record, values)
    } catch (error) {
      if ((error as { status?: number })?.status === 404) this.canJudge = false
      session.notJudged(asked)
      return
    }
    if (session !== this.session || this.closed) return
    session.takeJudged(asked, judged)
    void this.ask()
  }

  private emit(put: Values): void {
    const view = { fieldStates: this.states, put }
    for (const listener of this.listeners) listener(view)
  }
}
