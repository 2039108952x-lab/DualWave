package io.dualwave.app.tile

import android.graphics.drawable.Icon
import android.os.Build
import android.service.quicksettings.Tile
import android.service.quicksettings.TileService
import io.dualwave.app.R
import io.dualwave.app.data.DualWaveRepository

/**
 * Android Quick Settings Tile allowing 1-tap toggle between Mode 1 (Exclusive) and Mode 2 (Mix)
 * straight from the notification shade.
 */
class DualWaveTileService : TileService() {
    override fun onStartListening() {
        super.onStartListening()
        syncTile()
    }

    override fun onClick() {
        super.onClick()
        DualWaveRepository.get(this).toggleMode()
        syncTile()
    }

    private fun syncTile() {
        val tile = qsTile ?: return
        val repo = DualWaveRepository.get(this)
        val snap = repo.snapshot.value
        val peer = repo.telemetry.value.connectedPeerName ?: snap.connectedPeerName
        val isMix = snap.arbiter.mode == "simultaneous_mix"
        tile.icon = Icon.createWithResource(this, R.drawable.ic_stat_dualwave)
        tile.state = if (peer != null) Tile.STATE_ACTIVE else Tile.STATE_INACTIVE
        tile.label = if (isMix) "双模：同时发声" else "双模：独占切换"
        if (Build.VERSION.SDK_INT >= 29) {
            tile.subtitle = peer?.let { "已连 $it" } ?: "未连接"
        }
        tile.updateTile()
    }
}
