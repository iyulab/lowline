import { LitElement, html } from 'lit'
import { customElement, property, query } from 'lit/decorators.js'
import '@formdown/ui'
import type { FormdownUI } from '@formdown/ui'
import { LowlineClient, type Attachment } from './client.js'
import { FormController } from './controller.js'
import { valuesOf, type Values } from './draft.js'
import { englishStrings, type FieldState, type Strings } from './session.js'

/** How long typing pauses before the decided fields are asked about again. */
const ASK_DELAY_MS = 300

interface FormdownUi extends HTMLElement {
  getSchema: FormdownUI['getSchema']
  content: string
  data: Record<string, unknown>
  fieldStates: Record<string, FieldState>
  updateData(data: Record<string, unknown>): void
}

/**
 * A formdown form whose decided fields are suggested from the records people confirmed. It asks the host's routes
 * (`src` — where `MapLowline` put them) what to show for form `form` while record `record` is written, draws each
 * suggestion in its field, keeps the account of what the person took or turned down, and sends it with the save.
 *
 * ```html
 * <lowline-form src="/lowline" form="intake" record="r-17"></lowline-form>
 * ```
 *
 * Set `content` to the form's formdown text and, for a record opened again, `data` to its values. `save()` saves it;
 * `lowline-saved` follows with `{ id, settledAt, values }`.
 */
@customElement('lowline-form')
export class LowlineForm extends LitElement {
  /** Where the host's routes are. */
  @property() src = '/lowline'

  /** The form, by the name the host defined it under. */
  @property() form = ''

  /** The record being written; opening a record again under its id keeps it from being evidence for itself. */
  @property() record = ''

  /** The form's formdown text. */
  @property() content = ''

  /** The record's values when it was opened. */
  @property({ attribute: false }) data: Record<string, unknown> = {}

  /** How often a field's answer is held back to check it, from 0 to 1. */
  @property({ type: Number }) rate = 0.05

  /**
   * The probability the host drew this record with to be settled again by a second person — an audit — from 0 (not
   * audited, the default) to 1. Audited, the form shows none of what the first settler or the decider said: the decided
   * fields' answers are held back with it as checks. Open the record with only the values it does not decide, and name
   * the second person with `settled-by`.
   */
  @property({ type: Number }) audit = 0

  /** The words said beside the decided fields, in the host's language (`koreanStrings` holds Korean ones). */
  @property({ attribute: false }) strings: Strings = englishStrings

  /**
   * The words formdown shows of its own — those of a field's «other» choice — in the host's language, given to it as they
   * are; a word left out keeps its English one. `@formdown/core/words/ko` holds Korean ones.
   */
  @property({ attribute: false }) words: FormdownUI['words'] = {}

  /**
   * What becomes of HTML written in the form's body, as formdown takes it: `trust` (the default) renders it, for a form
   * you or your team wrote; `escape` shows it as text, for a form someone else wrote.
   */
  @property({ attribute: 'body-html' }) bodyHtml: FormdownUI['bodyHtml'] = 'trust'

  /**
   * Whether a suggestion the engine allows to go in unasked is put in as the field's starting value. Off by default: a
   * value in a field reads as the person's own, so a suggestion stays beside the field until the person takes it. A host
   * that turns it on puts values in before anyone looks, and a value put in and saved unchanged is settled as taken.
   */
  @property({ type: Boolean }) prefill = false

  /**
   * How often a suggestion's promise — how often a suggestion like it has been right, as a count out of ten — is shown
   * beside it, from 0 to 1. Off (0) by default. Drawn once for each suggestion shown, and the draw is sent with the save,
   * so a host can measure whether showing it helps people settle rightly before turning it on for everyone.
   */
  @property({ type: Number, attribute: 'promise-rate' }) promiseRate = 0

  /** Who is writing, as an opaque id the host gives — one person, one id; not a name. Sent with the save when set. */
  @property({ attribute: 'settled-by' }) settledBy = ''

  /** The batch the record is written in, when several come at once from one source. Sent with the save when set. */
  @property() batch = ''

  @query('formdown-ui') private formdown?: FormdownUi

  private controller?: FormController
  private client = new LowlineClient(this.src)
  private fieldStates: Record<string, FieldState> = {}

  protected override createRenderRoot() {
    return this
  }

  protected override willUpdate(changed: Map<PropertyKey, unknown>): void {
    if (changed.has('src')) this.client = new LowlineClient(this.src)
    this.controller ??= this.makeController()
    const controller = this.controller
    // A new place or rate is used from the next call, and the record being written keeps its account.
    controller.transport = this.client
    controller.rate = this.rate
    controller.form = this.form
    controller.prefill = this.prefill
    controller.promiseRate = this.promiseRate
    controller.strings = this.strings
    controller.settledBy = this.settledBy
    controller.batch = this.batch
    if (changed.has('record') || changed.has('form') || changed.has('data') || changed.has('content') || changed.has('audit')) {
      this.opening = true
    }
  }

  /** Whether the record is to be opened again once drawn: the values it was opened with are taken before anything is suggested. */
  private opening = false

  protected override updated(): void {
    if (!this.opening) return
    this.opening = false
    this.fieldStates = {}
    if (this.form && this.record) void this.controller?.open(this.record, valuesOf(this.data), this.audit)
  }

  private makeController(): FormController {
    const controller = new FormController({
      transport: this.client,
      form: this.form,
      rate: this.rate,
      delayMs: ASK_DELAY_MS,
      // Read when a note is said: formdown has read the form's text by the time an answer comes.
      names: {
        field: (field) => this.formdown?.getSchema()?.[field]?.label,
        value: (field, value) => this.formdown?.getSchema()?.[field]?.options?.find((o) => o.value === value)?.label,
      },
      onUnavailable: (error) =>
        // Suggestions are an aid: without them the form is filled in by hand.
        this.dispatchEvent(new CustomEvent('lowline-unavailable', { detail: { error }, bubbles: true, composed: true })),
    })
    controller.subscribe(({ fieldStates, put }) => {
      this.fieldStates = fieldStates
      const formdown = this.formdown
      if (!formdown) return
      if (Object.keys(put).length > 0) formdown.updateData({ ...formdown.data, ...put })
      formdown.fieldStates = fieldStates
    })
    return controller
  }

  override render() {
    return html`<formdown-ui
      .content=${this.content}
      .data=${this.data}
      .words=${this.words}
      .bodyHtml=${this.bodyHtml}
      .fieldStates=${this.fieldStates}
      @formdown-change=${this.changed}
      @formdown-suggestion-pick=${this.picked}
      @formdown-suggestion-decline=${this.declined}
    ></formdown-ui>`
  }

  /** The values the form holds now. */
  values(): Values {
    return valuesOf(this.formdown?.data ?? this.data)
  }

  /** Saves the record as it stands, with the account of what was shown and done; what is written next starts here. */
  save(): Promise<{ id: string; settledAt: string }> {
    return this.settleWith(true)
  }

  /**
   * For a host that stores the record through its own API first: sends only the account of what was shown and done,
   * and the host's engine learns the record as the host stored it (`Saved` in .NET). What is written next starts here.
   */
  settle(): Promise<{ id: string; settledAt: string }> {
    return this.settleWith(false)
  }

  private async settleWith(send: boolean): Promise<{ id: string; settledAt: string }> {
    if (!this.controller || !this.form || !this.record) throw new Error('lowline-form needs a form and a record to save')
    const values = this.values()
    const saved = await this.controller.settle({ values, send })
    this.dispatchEvent(new CustomEvent('lowline-saved', { detail: { ...saved, values }, bubbles: true, composed: true }))
    return saved
  }

  /**
   * Fills the record from `text` — what the person wrote — and `attachments` — what they showed: a photo, a scan —
   * through the host's model: each value it gives is offered in its field for the person to take. Nothing is put in
   * on its own.
   */
  fill(text: string, attachments?: Attachment[]): Promise<void> {
    return this.controller?.fill(text, attachments) ?? Promise.resolve()
  }

  /** Asks again what to show for the decided fields still open. */
  ask(): Promise<void> {
    return this.controller?.ask() ?? Promise.resolve()
  }

  private changed = () => {
    this.controller?.changed(this.values())
  }

  private picked = (event: Event) => {
    const { field, value } = (event as CustomEvent<{ field: string; value: string }>).detail
    this.controller?.pick(field, value)
  }

  private declined = (event: Event) => {
    const { field } = (event as CustomEvent<{ field: string }>).detail
    this.controller?.decline(field)
  }

  override disconnectedCallback(): void {
    super.disconnectedCallback()
    this.controller?.cancel()
  }
}

declare global {
  interface HTMLElementTagNameMap {
    'lowline-form': LowlineForm
  }
}
