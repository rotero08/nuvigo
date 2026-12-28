package com.nuvio.app.nuvigo

import com.nuvio.app.features.home.HomeCatalogPreference
import com.nuvio.app.features.home.HomeCatalogSettingsRepository
import com.nuvio.app.features.home.HomeCatalogSettingsSnapshot
import com.nuvio.app.features.home.HomeCatalogSettingsStorage
import com.nuvio.app.features.home.SyncCatalogItem
import com.nuvio.app.features.home.SyncHomeCatalogPayload

/*
 * Where our rows are in Nuvio's home. Nuvio puts rows that it does not know at the end, and takes the order of the others
 * from the account, which knows nothing of ours. The versions for computers and phones have this in common.
 */

/** Nuvio keeps rows with this start to itself. All others go to the account, and from there to other devices. */
private const val LOCAL = "server:"

/** The start of the names of ours. Nuvio only keeps the place of a row that the account does not know if its name has three colons. */
internal const val STUDY_ROW = "${LOCAL}nuvigo:row:"

/**
 * Rows that this Nuvio has never had start at the top, below those of ours that are there. From then on they are where
 * somebody moves them.
 */
internal fun studyPlace(ours: List<String>) {
    var new = emptyList<String>()
    // Nuvio may be sorting its rows in another thread, and then keeps what it began with.
    repeat(3) {
        val now = HomeCatalogSettingsRepository.snapshot()
        new = ours.filter { key -> now.preferences[key].let { it == null || key in new && it.heroSourceEnabled } }
        // Nothing may be saved over an order that Nuvio has not read yet.
        if (new.isEmpty() || now.preferences.isEmpty() && !HomeCatalogSettingsStorage.loadPayload().isNullOrBlank()) return
        place(new, ours, now)
    }
}

private fun place(new: List<String>, ours: List<String>, now: HomeCatalogSettingsSnapshot) {
    val order = now.preferences.entries.sortedBy { it.value.order }.mapTo(mutableListOf()) { it.key }
    for (key in new) {
        if (key in order) continue
        // One that somebody has moved far down takes no others along.
        val before = ours.takeWhile { it != key }.map(order::indexOf).filter { it < ours.size + 2 }
        order.add((before.maxOrNull() ?: -1) + 1, key)
    }
    val rows = order.mapIndexed { at, key -> item(key, now.preferences[key], at) }
    HomeCatalogSettingsRepository.applyFromRemote(SyncHomeCatalogPayload(now.showCatalogType, now.hideUnreleasedContent, rows))
    // Nuvio takes two rows for the wide pictures at the top, and those stay the ones that somebody has chosen.
    new.forEach { HomeCatalogSettingsRepository.setHeroSourceEnabled(it, false) }
}

/** The order of the account with the rows that are only on this device: each stays behind the one that it is behind now. */
internal fun studyOrder(account: SyncHomeCatalogPayload): SyncHomeCatalogPayload {
    val theirs = account.items.sortedBy { it.order }
    val known = theirs.mapTo(mutableSetOf(), ::name)
    val behind = mutableMapOf<String?, List<SyncCatalogItem>>()
    var last: String? = null
    for ((key, row) in HomeCatalogSettingsRepository.snapshot().preferences.entries.sortedBy { it.value.order }) {
        if (key in known) last = key else if (key.startsWith(LOCAL)) behind[last] = behind[last].orEmpty() + item(key, row)
    }
    if (behind.isEmpty()) return account
    val all = behind[null].orEmpty() + theirs.flatMap { listOf(it) + behind[name(it)].orEmpty() }
    return account.copy(items = all.mapIndexed { at, item -> item.copy(order = at) })
}

private fun item(key: String, row: HomeCatalogPreference?, order: Int = 0) =
    SyncCatalogItem(addonId = "", type = "", catalogId = "", enabled = row?.enabled ?: true, order = order, customTitle = row?.customTitle.orEmpty(), key = key)

/** What Nuvio calls a row that comes from the account. Older versions send its parts. */
private fun name(item: SyncCatalogItem) = item.key.ifBlank { if (item.isCollection) "collection_${item.collectionId}" else "${item.addonId}:${item.type}:${item.catalogId}" }
