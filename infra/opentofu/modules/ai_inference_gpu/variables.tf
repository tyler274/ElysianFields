variable "project_id" {
  description = "GCP project ID."
  type        = string
}

variable "region" {
  description = "Cloud Run v2 region with L4 GPU availability."
  type        = string
}

variable "service_name" {
  description = "Cloud Run v2 service name for the optional L4 GPU LLM server."
  type        = string
}

variable "container_image" {
  description = "OpenAI-compatible GPU LLM container image URI."
  type        = string
}

variable "service_account_email" {
  description = "Least-privilege runtime service account email."
  type        = string
}

variable "max_instance_count" {
  description = "Maximum L4 GPU instances."
  type        = number
  default     = 1
}

variable "labels" {
  description = "Resource labels."
  type        = map(string)
  default     = {}
}
