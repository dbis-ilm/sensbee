<script setup lang="ts">
import { onMounted, ref } from 'vue'

import AppName from '@/shared/components/AppName.vue'
import { config, session } from '@/state'
import type { IdentityProvider } from './types'

const idps = ref<IdentityProvider[]>([])
const idpError = ref<string | null>(null)
const loadingIdps = ref(true)
const devLoginAvailable = ref(false)
const busy = ref(false)

onMounted(() => {
  void loadIdentityProviders()
  void checkDevLogin()
})

async function loadIdentityProviders(): Promise<void> {
  try {
    idps.value = await session.listIdentityProviders()
  } catch (error) {
    idpError.value = error instanceof Error ? error.message : String(error)
  } finally {
    loadingIdps.value = false
  }
}

async function checkDevLogin(): Promise<void> {
  devLoginAvailable.value = await session.isDevLoginAvailable()
}

async function devLogin(): Promise<void> {
  busy.value = true
  try {
    await session.tryDevLogin()
  } finally {
    busy.value = false
  }
}
</script>

<template>
  <div class="container mt-5" style="max-width: 400px">
    <div class="d-flex">
      <AppName />
    </div>

    <hr>

    <div class="card mx-auto mb-2">
      <div class="card-body bg-body-tertiary">
        <h5>Public Access</h5>
        <hr>
        <button type="button" class="btn btn-secondary w-100" :disabled="busy" @click="session.loginAsGuest()">
          Use Guest Access
        </button>
      </div>
    </div>

    <div class="card mx-auto">
      <div class="card-body bg-body-tertiary pb-3">
        <h5>OpenID Connect</h5>

        <hr>

        <div class="m-auto">
          <template v-if="loadingIdps">Loading ...</template>
          <template v-else-if="idpError">
            Failed to fetch IDP list due to<br>
            <span class="text-danger">{{ idpError }}</span>
          </template>
          <template v-else-if="idps.length === 0">No external Identity Provider available.</template>

          <button
            v-for="idp in idps"
            :key="idp.final_url"
            type="button"
            class="btn btn-primary w-100 mb-2"
            :disabled="busy"
            @click="session.loginWithIdentityProvider(idp)"
          >
            {{ idp.name }}
          </button>
        </div>

        <div v-if="devLoginAvailable">
          <hr>
          <button type="button" class="btn btn-secondary w-100" :disabled="busy" @click="devLogin">
            <i class="bi bi-person-badge-fill"></i>&nbsp;&nbsp;Development Access
          </button>
        </div>
      </div>
    </div>

    <hr>

    <div class="d-flex justify-content-between">
      <div>
        <a href="https://github.com/dbis-ilm/sensbee" class="link-body-emphasis me-1" aria-label="GitHub">
          <i class="bi bi-github"></i>
        </a>
        <a href="https://dbgit.prakinf.tu-ilmenau.de/code/sensbee" class="link-body-emphasis" aria-label="GitLab">
          <i class="bi bi-gitlab"></i>
        </a>
      </div>
      <div>v{{ config.appVersion }}</div>
    </div>
  </div>
</template>
