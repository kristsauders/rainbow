// main.bicep - Meadow News cloud origin + Azure Front Door Standard edge (C16).
//
// Owner decisions (2027-01-01, cloud-plan.md section 7):
//   - Azure VM (default Standard_B1s) behind Azure Front Door Standard.
//   - The origin NSG admits inbound 443 ONLY from the AzureFrontDoor.Backend
//     service tag, plus SSH only from the admin CIDR. Recorded dependency:
//     the C09 rate limiter trusts X-Forwarded-For (cloud.trust_forwarded_for)
//     only because nothing but the edge can reach the origin - keep the NSG
//     AFD-only or the bucket keys become spoofable.
//   - meadow.news custom domain with an Azure-managed (first-party)
//     certificate; DNS validation from GoDaddy is a post-deploy step
//     (SETUP.md section 5 - note the GoDaddy apex-CNAME constraint there).
//   - Custom WAF rules only (the owner's jacksonlights pattern); managed rule
//     sets are Premium and are not used. Origin group, routes, health probe
//     and the WAF policy are created after this deployment per SETUP.md
//     sections 6-8 so the owner reviews the edge config by hand.
//   - Azure Budget alert at a small monthly amount (parameter).
//
// Secrets never appear here, in parameter files or in deployment outputs:
// the OpenRouter key is read by deploy-cloud-azure.sh from env/prompt
// without echoing and written to the host (and optionally Key Vault) after
// this deployment.
//
// API versions verified 2027-01-01 against `az bicep build` (azure-cli
// 2.94.1, cdn extension 1.0.0b3) and the Azure docs; re-check at deploy
// time (C20) per the repo's check-the-outside-world rule.

@description('Region for the regional resources. Front Door itself is global.')
param location string = 'westeurope'

@description('VM size. B1s is the owner pick (~$16/mo); B1ms/B2s are the documented parameter options.')
@allowed([
  'Standard_B1s'
  'Standard_B1ms'
  'Standard_B2s'
])
param vmSize string = 'Standard_B1s'

// C20 (2027-01-02): the deploy API refuses the old default `admin`
// (disallowed-username list, aka.ms/vmosprofile); the params file carries
// the concrete value.
@description('Admin username created by the cloud-init template. This template substitutes it into deploy/cloud/user-data.yaml, so the two cannot drift.')
@minLength(1)
@maxLength(32)
param adminUsername string = 'meadowadmin'

@description('Admin SSH PUBLIC key (replaces __ADMIN_SSH_PUBLIC_KEY__ in the cloud-init template). Never a private key.')
param adminSshPublicKey string

@description('Source CIDR allowed to SSH (replaces __ADMIN_SSH_CIDR__ in the cloud-init template), e.g. a /32.')
param adminSshCidr string

@description('Public domain served through Front Door with an Azure-managed certificate.')
param domainName string = 'meadow.news'

@description('Name of the monthly cost-budget alert. Unique within the subscription scope the budget is created at.')
param budgetName string = 'meadow-monthly-budget'

@description('Monthly cost-budget alert amount in USD. Default covers VM (~$16) + Front Door base ($35) with headroom; egress beyond the free tier adds to it.')
@minValue(1)
param budgetAmountUsd int = 60

@description('Budget alert contact emails. The placeholder must be replaced with a real address at deploy time; never commit one.')
param budgetContactEmails array = ['ops@example.invalid']

@description('Budget period start. Defaults to the first of the current month (Azure rejects past or far-future starts).')
param budgetStartDate string = '${utcNow('yyyy')}-${utcNow('MM')}-01T00:00:00Z'

var vmName = 'meadow-origin'
var vnetName = 'meadow-vnet'
var subnetName = 'snet-origin'
var nsgName = 'meadow-nsg'
var pipName = 'meadow-origin-pip'
var nicName = 'meadow-origin-nic'
var afdProfileName = 'meadow-afd'
// Endpoint names are globally unique; the RG id suffix keeps redeploys stable.
var afdEndpointName = 'meadow-endpoint-${uniqueString(resourceGroup().id)}'
var customDomainName = replace(domainName, '.', '-')

// Cloud-init: the shared, provider-neutral C13 template with its two
// placeholders replaced. The exact-line substitutions for the username keep
// the template the single source of truth; if a line ever stops matching,
// the VM osProfile user and the cloud-init user diverge and the first SSH
// health check (C20) fails loudly instead of locking anyone out silently.
//
// C20 (2027-01-02): the public key replaces the exact list line, not the
// bare token: the template's admin-readiness check greps authorized_keys
// for the literal `__ADMIN_SSH_PUBLIC_KEY__` sentinel to detect an
// unreplaced template. A whole-file replace rewrote the sentinel to the
// real key too, so the grep matched and cloud-init skipped the SSH
// hardening and ufw on the first boot (found live on the C20 deploy).
var cloudInit = replace(
  replace(
    replace(
      replace(
        loadTextContent('../user-data.yaml'),
        '      - __ADMIN_SSH_PUBLIC_KEY__',
        '      - ${adminSshPublicKey}'),
      '__ADMIN_SSH_CIDR__',
      adminSshCidr),
    '  - name: admin # PLACEHOLDER: pick the admin username before deploy',
    '  - name: ${adminUsername}'),
  'getent passwd admin ',
  'getent passwd ${adminUsername} ')

// ---------------------------------------------------------------------------
// Network: one VNet, one subnet, NSG with the two allowed inbound rules.
// Azure's default rules still deny everything else inbound; outbound stays
// default-allow (the app needs DNS/HTTPS to feed sources and openrouter.ai).
// ---------------------------------------------------------------------------

resource nsg 'Microsoft.Network/networkSecurityGroups@2024-05-01' = {
  name: nsgName
  location: location
}

resource nsgRuleAfd 'Microsoft.Network/networkSecurityGroups/securityRules@2024-05-01' = {
  parent: nsg
  name: 'AllowAfdHttpsFromBackend'
  properties: {
    description: 'Inbound 443 only from the Azure Front Door backend service tag (owner decision 2027-01-01).'
    protocol: 'Tcp'
    direction: 'Inbound'
    access: 'Allow'
    priority: 100
    sourceAddressPrefix: 'AzureFrontDoor.Backend'
    sourcePortRange: '*'
    destinationAddressPrefix: '*'
    destinationPortRange: '443'
  }
}

resource nsgRuleSsh 'Microsoft.Network/networkSecurityGroups/securityRules@2024-05-01' = {
  parent: nsg
  name: 'AllowAdminSsh'
  properties: {
    description: 'SSH only from the admin CIDR.'
    protocol: 'Tcp'
    direction: 'Inbound'
    access: 'Allow'
    priority: 110
    sourceAddressPrefix: adminSshCidr
    sourcePortRange: '*'
    destinationAddressPrefix: '*'
    destinationPortRange: '22'
  }
}

resource vnet 'Microsoft.Network/virtualNetworks@2024-05-01' = {
  name: vnetName
  location: location
  properties: {
    addressSpace: {
      addressPrefixes: [
        '10.0.0.0/16'
      ]
    }
    subnets: [
      {
        name: subnetName
        properties: {
          addressPrefix: '10.0.1.0/24'
          networkSecurityGroup: {
            id: nsg.id
          }
        }
      }
    ]
  }
}

// Standard public IP: Front Door Standard needs a public origin (private
// link is Premium-only, owner decision 2027-01-01). The NSG above is what
// keeps it edge-only in practice.
resource pip 'Microsoft.Network/publicIPAddresses@2024-05-01' = {
  name: pipName
  location: location
  sku: {
    name: 'Standard'
  }
  properties: {
    publicIPAllocationMethod: 'Static'
  }
}

resource nic 'Microsoft.Network/networkInterfaces@2024-05-01' = {
  name: nicName
  location: location
  properties: {
    ipConfigurations: [
      {
        name: 'ipconfig1'
        properties: {
          subnet: {
            id: resourceId('Microsoft.Network/virtualNetworks/subnets', vnetName, subnetName)
          }
          publicIPAddress: {
            id: pip.id
          }
          privateIPAllocationMethod: 'Dynamic'
        }
      }
    ]
  }
}

// ---------------------------------------------------------------------------
// VM: Ubuntu 24.04 LTS (gen2), default Standard_B1s, 30 GB Standard SSD.
// cloud-init from the shared C13 template does the host hardening and, when
// the package tarball is staged at /var/tmp, the app install.
// ---------------------------------------------------------------------------

resource vm 'Microsoft.Compute/virtualMachines@2024-03-01' = {
  name: vmName
  location: location
  properties: {
    hardwareProfile: {
      vmSize: vmSize
    }
    storageProfile: {
      imageReference: {
        publisher: 'Canonical'
        // C20 (2027-01-02): the former `0001-com-ubuntu-server-noble` /
        // `24_04-lts-gen2` reference no longer validates; the live eastus
        // catalog carries the 24.04 image as offer `ubuntu-24_04-lts`, sku
        // `server` (the gen2 sku; gen1 is `server-gen1`), latest version
        // 24.04.202612220, checked against the catalog at deploy time.
        offer: 'ubuntu-24_04-lts'
        sku: 'server'
        version: 'latest'
      }
      osDisk: {
        createOption: 'FromImage'
        osType: 'Linux'
        caching: 'ReadWrite'
        diskSizeGB: 30
        managedDisk: {
          storageAccountType: 'StandardSSD_LRS'
        }
      }
    }
    osProfile: {
      computerName: vmName
      adminUsername: adminUsername
      linuxConfiguration: {
        disablePasswordAuthentication: true
        // C20 (2027-01-02): the VM resource must declare its credential at
        // the ARM level (the API refuses a Linux profile with neither SSH
        // keys nor a password; cloud-init alone does not count). Same
        // public key the cloud-init template substitutes; both land in
        // authorized_keys and duplicate entries are harmless.
        ssh: {
          publicKeys: [
            {
              // C20 (2027-01-02): this API requires an explicit path.
              path: '/home/${adminUsername}/.ssh/authorized_keys'
              keyData: adminSshPublicKey
            }
          ]
        }
      }
      customData: base64(cloudInit)
    }
    networkProfile: {
      networkInterfaces: [
        {
          id: nic.id
          properties: {
            primary: true
          }
        }
      ]
    }
  }
}

// ---------------------------------------------------------------------------
// Azure Front Door Standard: global profile, one endpoint, the custom domain
// with an Azure first-party managed certificate. Origin group, origins,
// routes and the WAF policy follow in SETUP.md (owner-reviewed steps).
// ---------------------------------------------------------------------------

resource afdProfile 'Microsoft.Cdn/profiles@2026-10-01' = {
  name: afdProfileName
  location: 'global'
  sku: {
    name: 'Standard_AzureFrontDoor'
  }
  properties: {
    originResponseTimeoutSeconds: 120
  }
}

resource afdEndpoint 'Microsoft.Cdn/profiles/afdEndpoints@2026-10-01' = {
  parent: afdProfile
  name: afdEndpointName
  location: 'Global'
  properties: {
    enabledState: 'Enabled'
  }
}

resource afdCustomDomain 'Microsoft.Cdn/profiles/customDomains@2026-10-01' = {
  parent: afdProfile
  name: customDomainName
  properties: {
    hostName: domainName
    tlsSettings: {
      // C20 (2027-01-02): the deploy API rejects
      // AzureFirstPartyManagedCertificate here; ManagedCertificate is the
      // managed-certificate type this profile accepts (CLI example shape,
      // checked against the cdn extension's model at deploy time). The
      // certificate issues once the GoDaddy TXT validation lands (SETUP
      // section 5).
      certificateType: 'ManagedCertificate'
      minimumTlsVersion: 'TLS12'
    }
  }
}

// ---------------------------------------------------------------------------
// Budget alert: monthly cost budget for this resource group (RG scope is
// supported by Microsoft.Consumption/budgets and the budget is deleted with
// the group by destroy-cloud-azure.sh). Notifications at 80% and 100%.
// ---------------------------------------------------------------------------

resource budget 'Microsoft.Consumption/budgets@2023-05-01' = {
  name: budgetName
  properties: {
    category: 'Cost'
    timeGrain: 'Monthly'
    amount: budgetAmountUsd
    timePeriod: {
      startDate: budgetStartDate
    }
    notifications: {
      nearLimit: {
        enabled: true
        threshold: 80
        thresholdType: 'Actual'
        operator: 'GreaterThan'
        contactEmails: budgetContactEmails
        contactRoles: [
          'Owner'
        ]
        locale: 'en-US'
      }
      atLimit: {
        enabled: true
        threshold: 100
        thresholdType: 'Actual'
        operator: 'GreaterThan'
        contactEmails: budgetContactEmails
        contactRoles: [
          'Owner'
        ]
        locale: 'en-US'
      }
    }
  }
}

// ---------------------------------------------------------------------------
// Outputs: everything the post-deploy steps (SETUP.md) need, no secrets.
// ---------------------------------------------------------------------------

output vmName string = vm.name
output publicIpAddress string = pip.properties.ipAddress
output afdProfileName string = afdProfile.name
output afdEndpointName string = afdEndpoint.name
output customDomainName string = afdCustomDomain.name
output budgetName string = budget.name