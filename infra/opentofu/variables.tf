variable "project_id" {
  description = "Target Google Cloud project ID placeholder (never commit real IDs)."
  type        = string
}

variable "region" {
  description = "Primary GCP region for Cloud Run, Artifact Registry, and regional buckets."
  type        = string
  default     = "us-central1"
}

variable "environment" {
  description = "Deployment environment label (for example starter or prod)."
  type        = string
  default     = "starter"

  validation {
    condition     = contains(["starter", "staging", "prod"], var.environment)
    error_message = "environment must be one of: starter, staging, prod."
  }
}

variable "starter_tier_mode" {
  description = "When true, enforces Cloud Run Starter/Free-friendly single-instance limits (max_instance_count clamped to 1)."
  type        = bool
  default     = true
}

variable "min_instance_count" {
  description = "Minimum warm Cloud Run instances for the game gateway (0 enables scale-to-zero)."
  type        = number
  default     = 0

  validation {
    condition     = var.min_instance_count >= 0 && var.min_instance_count <= 20
    error_message = "min_instance_count must be between 0 and 20."
  }
}

variable "max_instance_count" {
  description = "Requested maximum Cloud Run instances for the game gateway (clamped to 1 when starter_tier_mode is true)."
  type        = number
  default     = 1

  validation {
    condition     = var.max_instance_count >= 1 && var.max_instance_count <= 100
    error_message = "max_instance_count must be between 1 and 100."
  }
}

variable "gateway_image" {
  description = "Full Artifact Registry image URI (with tag or digest) for ef-ws-multiplayer-gateway."
  type        = string
  default     = "us-central1-docker.pkg.dev/your-gcp-project-id/ef-game-gateway/ef-ws-multiplayer-gateway:latest"
}

variable "artifact_repository_id" {
  description = "Artifact Registry Docker repository ID."
  type        = string
  default     = "ef-game-gateway"
}

variable "downloads_bucket_name" {
  description = "Globally unique GCS bucket name for multi-platform client downloads and WASM bundles."
  type        = string
  default     = "your-gcp-project-id-ef-downloads"
}

variable "downloads_public_read" {
  description = "Opt-in toggle granting roles/storage.objectViewer to allUsers on the downloads bucket."
  type        = bool
  default     = false
}

variable "downloads_allowed_origins" {
  description = "CORS origins allowed to fetch WASM/release assets from the downloads bucket."
  type        = list(string)
  default     = ["https://example.invalid"]
}

variable "enable_cloud_cdn" {
  description = "Optional toggle to provision a Cloud CDN backend bucket + URL map stub for downloads."
  type        = bool
  default     = false
}

variable "downloads_base_url" {
  description = "Public HTTPS base URL injected into EF_DOWNLOADS_BASE_URL on the gateway container."
  type        = string
  default     = "https://storage.googleapis.com/your-gcp-project-id-ef-downloads"

  validation {
    condition     = startswith(var.downloads_base_url, "https://")
    error_message = "downloads_base_url must use https://."
  }
}

variable "ai_backend" {
  description = "Server-side AI inference backend selector (offline_fallback, gemini_api, or local_llm_gpu)."
  type        = string
  default     = "offline_fallback"

  validation {
    condition     = contains(["offline_fallback", "gemini_api", "local_llm_gpu"], var.ai_backend)
    error_message = "ai_backend must be offline_fallback, gemini_api, or local_llm_gpu."
  }
}

variable "gemini_api_key_secret_id" {
  description = "Secret Manager secret ID (no value/literal!) storing GEMINI_API_KEY for server-side proxy calls."
  type        = string
  default     = "ef-gemini-api-key"
}

variable "gemini_secret_version" {
  description = "Explicit immutable Secret Manager version number for GEMINI_API_KEY (avoid floating latest)."
  type        = string
  default     = "1"

  validation {
    condition     = can(regex("^[1-9][0-9]*$", var.gemini_secret_version))
    error_message = "gemini_secret_version must be a positive numeric Secret Manager version pin."
  }
}

variable "allow_unauthenticated" {
  description = "Explicitly grant roles/run.invoker to allUsers on the public game gateway (defaults false)."
  type        = bool
  default     = false
}

variable "enable_gpu_llm" {
  description = "Enable optional scale-to-zero Cloud Run v2 NVIDIA L4 (24 GiB VRAM) local LLM service (paid GCP only)."
  type        = bool
  default     = false
}

variable "gpu_llm_image" {
  description = "Full container image URI for the optional OpenAI-compatible L4 GPU local LLM server."
  type        = string
  default     = "us-central1-docker.pkg.dev/your-gcp-project-id/ef-game-gateway/ef-local-llm-gpu:latest"
}

variable "gpu_llm_max_instances" {
  description = "Maximum instances for the optional L4 GPU LLM service."
  type        = number
  default     = 1

  validation {
    condition     = var.gpu_llm_max_instances >= 1 && var.gpu_llm_max_instances <= 10
    error_message = "gpu_llm_max_instances must be between 1 and 10."
  }
}

variable "github_repository" {
  description = "GitHub repository in owner/repo format authorized for OIDC Workload Identity Federation."
  type        = string
  default     = "your-org/your-repo"

  validation {
    condition     = can(regex("^[A-Za-z0-9._-]+/[A-Za-z0-9._-]+$", var.github_repository))
    error_message = "github_repository must match owner/repo format."
  }
}

variable "github_repository_id" {
  description = "Optional immutable numeric GitHub repository ID for extra OIDC anti-squatting binding."
  type        = string
  default     = ""

  validation {
    condition     = var.github_repository_id == "" || can(regex("^[0-9]+$", var.github_repository_id))
    error_message = "github_repository_id must be empty or digits only."
  }
}

variable "enable_uptime_check" {
  description = "Provision HTTP /healthz Cloud Monitoring uptime check and alert policy skeletons."
  type        = bool
  default     = true
}

variable "alert_notification_channels" {
  description = "Optional Cloud Monitoring notification channel resource names."
  type        = list(string)
  default     = []
}

variable "labels" {
  description = "Common labels applied across all managed GCP resources."
  type        = map(string)
  default = {
    app        = "elysian-fields"
    managed_by = "opentofu"
  }
}
