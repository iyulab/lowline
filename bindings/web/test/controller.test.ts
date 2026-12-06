import { describe, expect, it } from 'vitest'
import { FormController, type Timers, type Transport, type View } from '../src/controller.js'
import type { Draft, Values } from '../src/draft.js'
import type { Proposal } from '../src/session.js'

const suggest = (field: string, value: string, prefill = false): Proposal => ({
  field,
  suggestion: { value, origin: 'decider', fit: 'exact' },
  prefill,
  layer: 'key',
  basis: [{ kind: 'value', field: 'customer', value: 'beta' }],
  abstain: null,
})

/** A call the test answers when it chooses. */
function deferred<T>() {
  let resolve!: (value: T) => void
  let reject!: (error: unknown) => void
  const promise = new Promise<T>((yes, no) => {
    resolve = yes
    reject = no
  })
  return { promise, resolve, reject }
}

/** Timers the test runs by hand. */
function handTimers() {
  const pending = new Map<number, () => void>()
  let next = 0
  const timers: Timers = {
    set: (run) => {
      pending.set(++next, run)
      return next
    },
    clear: (handle) => void pending.delete(handle as number),
  }
  return {
    timers,
    pending: () => pending.size,
    run: () => {
      const runs = [...pending.values()]
      pending.clear()
      for (const run of runs) run()
    },
  }
}

/**
 * A host's own routes: what the controller sent, and each propose answered when the test says. Nothing here is
 * `LowlineClient` — the controller is given functions.
 */
function ownRoutes() {
  const proposes: { values: Values; answer: ReturnType<typeof deferred<Proposal[]>> }[] = []
  const settles: { id: string; draft: unknown; saved?: Values }[] = []
  const transport: Transport = {
    propose: (_form, _id, values) => {
      const answer = deferred<Proposal[]>()
      proposes.push({ values, answer })
      return answer.promise
    },
    settle: async (_form, id, draft: Draft, saved) => {
      settles.push({ id, draft: JSON.parse(JSON.stringify(draft)), saved })
      return { id, settledAt: '2026-12-06T00:00:00Z' }
    },
  }
  return { transport, proposes, settles }
}

const flush = () => new Promise((resolve) => setTimeout(resolve, 0))

function controllerOn(transport: Transport, extra: Partial<ConstructorParameters<typeof FormController>[0]> = {}) {
  const hand = handTimers()
  let now = 0
  const controller = new FormController({
    transport,
    form: 'intake',
    rate: 0,
    random: () => 1,
    clock: () => now,
    timers: hand.timers,
    ...extra,
  })
  const views: View[] = []
  controller.subscribe((view) => views.push(view))
  return { controller, hand, views, at: (ms: number) => (now = ms) }
}

describe('FormController', () => {
  it('drops an answer that comes after a newer ask has been answered', async () => {
    const routes = ownRoutes()
    const { controller, views } = controllerOn(routes.transport)
    void controller.open('r-1', { customer: 'alpha' })
    controller.changed({ customer: 'beta' })
    void controller.ask()
    expect(routes.proposes.map((p) => p.values.customer)).toEqual(['alpha', 'beta'])

    routes.proposes[1].answer.resolve([suggest('owner', 'lee')])
    await flush()
    routes.proposes[0].answer.resolve([suggest('owner', 'kim')])
    await flush()

    expect(views.at(-1)?.fieldStates.owner?.suggestions).toEqual(['lee'])
  })

  it('drops an answer for the record before once another is opened', async () => {
    const routes = ownRoutes()
    const { controller, views } = controllerOn(routes.transport)
    void controller.open('r-1', { customer: 'alpha' })
    void controller.open('r-2', { customer: 'beta' })
    routes.proposes[0].answer.resolve([suggest('owner', 'kim')])
    await flush()
    expect(views.every((v) => !v.fieldStates.owner)).toBe(true)
  })

  it('asks once typing pauses, not on every change', () => {
    const routes = ownRoutes()
    const { controller, hand } = controllerOn(routes.transport)
    void controller.open('r-1', {})
    controller.changed({ customer: 'b' })
    controller.changed({ customer: 'be' })
    controller.changed({ customer: 'beta' })
    expect(hand.pending()).toBe(1)
    hand.run()
    expect(routes.proposes.map((p) => p.values.customer)).toEqual([undefined, 'beta'])
  })

  it('puts in a suggestion allowed to go in unasked only when the host turns it on, and empties it when turned down', async () => {
    const routes = ownRoutes()
    const { controller, views } = controllerOn(routes.transport, { prefill: true })
    void controller.open('r-1', { customer: 'beta' })
    routes.proposes[0].answer.resolve([suggest('owner', 'lee', true)])
    await flush()
    expect(views.at(-1)?.put).toEqual({ owner: 'lee' })
    expect(controller.values.owner).toBe('lee')

    controller.decline('owner')
    expect(views.at(-1)?.put).toEqual({ owner: '' })
    expect(views.at(-1)?.fieldStates.owner).toBeUndefined()
  })

  it('settles with when the record was opened and saved, and the order values arrived in', async () => {
    const routes = ownRoutes()
    const { controller, at } = controllerOn(routes.transport)
    at(1000)
    void controller.open('r-1', {})
    at(1500)
    controller.changed({ customer: 'beta' })
    routes.proposes[0].answer.resolve([suggest('owner', 'lee')])
    await flush()
    at(2400)
    controller.pick('owner', 'lee')
    at(3000)
    controller.settledBy = 'p-7'
    const settled = await controller.settle()

    expect(settled.id).toBe('r-1')
    const draft = routes.settles[0].draft as Record<string, unknown>
    expect(draft.opened_at).toBe(1000)
    expect(draft.saved_at).toBe(3000)
    expect(draft.arrival).toEqual(['customer', 'owner'])
    expect(draft.by).toBe('p-7')
    expect(routes.settles[0].saved).toBeUndefined()
  })

  it('sends the values with the settle when the host has it save them', async () => {
    const routes = ownRoutes()
    const { controller } = controllerOn(routes.transport)
    void controller.open('r-1', {})
    await controller.settle({ values: { customer: 'beta' }, send: true })
    expect(routes.settles[0].saved).toEqual({ customer: 'beta' })
  })

  it('says the routes did not answer, and the form goes on by hand', async () => {
    const routes = ownRoutes()
    const errors: unknown[] = []
    const { controller } = controllerOn(routes.transport, { onUnavailable: (e) => errors.push(e) })
    const asked = controller.open('r-1', {})
    routes.proposes[0].answer.reject(new Error('offline'))
    await asked
    expect(errors).toHaveLength(1)
  })

  it('judges what the records could not answer once, then shows the judgement', async () => {
    const routes = ownRoutes()
    let judges = 0
    const transport: Transport = {
      ...routes.transport,
      judge: async () => {
        judges++
        return [suggest('cause', 'wear')]
      },
    }
    const { controller, views } = controllerOn(transport)
    void controller.open('r-1', { note: 'grinding noise' })
    const needs: Proposal = { field: 'cause', suggestion: null, prefill: false, layer: null, basis: [], abstain: 'needs-judgement', asks: [['note', 'grinding noise']] }
    routes.proposes[0].answer.resolve([needs])
    await flush()
    routes.proposes[1].answer.resolve([needs])
    await flush()
    expect(judges).toBe(1)
    expect(views.at(-1)?.fieldStates.cause?.suggestions).toEqual(['wear'])
  })

  it('asks nothing more once closed', async () => {
    const routes = ownRoutes()
    const { controller, hand, views } = controllerOn(routes.transport)
    void controller.open('r-1', {})
    controller.changed({ customer: 'beta' })
    controller.close()
    expect(hand.pending()).toBe(0)
    routes.proposes[0].answer.resolve([suggest('owner', 'lee')])
    await flush()
    expect(controller.draft?.fields.owner).toBeUndefined()
  })

  it('does not take into the next record an answer asked for the one just settled', async () => {
    const routes = ownRoutes()
    const { controller } = controllerOn(routes.transport)
    void controller.open('r-1', { customer: 'beta' })
    await controller.settle()
    routes.proposes[0].answer.resolve([suggest('owner', 'lee')])
    await flush()
    expect(controller.draft?.fields.owner).toBeUndefined()
  })
})
